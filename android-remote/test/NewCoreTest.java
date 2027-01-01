import java.io.ByteArrayInputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Audio;
import io.github.kobaaiapps.waai.core.BulkClient;
import io.github.kobaaiapps.waai.core.Choice;
import io.github.kobaaiapps.waai.core.Dim;
import io.github.kobaaiapps.waai.core.Hid;
import io.github.kobaaiapps.waai.core.Hogp;
import io.github.kobaaiapps.waai.core.Layout;
import io.github.kobaaiapps.waai.core.LineIn;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Mates;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.Reply;
import io.github.kobaaiapps.waai.core.Ptp;
import io.github.kobaaiapps.waai.core.Router;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.UsbPick;
import io.github.kobaaiapps.waai.core.Screen;
import io.github.kobaaiapps.waai.core.Tls;

/**
 * 段1b の core の試験（javac と java だけ）: TLS の値・Bluetooth の報告・JIS/US の表・送る口（並べ替えの間は送らない）・道の選び方・並び。
 * -Dpeer.port=<番号> が付いていれば、Python の TLS サーバー（test/tls_peer.py）に Java の SSLSocket でつなぐ試験もする。
 */
public class NewCoreTest {
    static int n;
    // 試験は組む時の既定（Defaults＝自分用の網）に頼らない＝探してよい網の頭を私用の網の偽の頭（10.0.x）へ差し替える（私たちの組み方の 2 つの網の時だけ・名前の順はそのまま）
    static {
        if (io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES.length == 2) {
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[0] = "10.0.41.";
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[1] = "10.0.132.";
        }
    }
    // pc-remote/testdata/test-cert.pem の値（DER の SHA-256）。main の先頭で証明書から MessageDigest で直に計算する
    // （公開の写しは試験の証明書を作り直す＝値を直書きしない・Tls.pin とは別の道で出して tls() で比べる）
    static String TEST_PIN = "";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    // 組む時の既定の網の表（Defaults.LAN_PREFIXES・LAN_NAMES）が空の組み方（公開の組み方）では、網の表に頼る確かめは飛ばす。
    // 自分用の組み方（網が 2 つ）では今までどおり全部回す（偽の頭 10.0.x へ差し替える上の static 部）。
    static boolean noLan(String what) {
        boolean none = io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES.length < 2 || io.github.kobaaiapps.waai.core.Defaults.LAN_NAMES.length < 2;
        if (none) System.out.println("  （網の表が空の組み方なので " + what + " の網の確かめは飛ばす）");
        return none;
    }

    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02x", x & 0xff));
        return sb.toString();
    }

    public static void main(String[] a) throws Exception {
        TEST_PIN = hex(java.security.MessageDigest.getInstance("SHA-256")
                .digest(cert((a.length > 0 ? a[0] : "pc-remote/testdata") + "/test-cert.pem").getEncoded()));
        tls(a.length > 0 ? a[0] : "pc-remote/testdata");
        hid();
        out();
        readOnlyAgents();
        gesture();
        router();
        pcs();
        layout();
        choices();
        screen();
        video123();
        audio130();   // PC の音（core の頭・印・形・溜め・詰まり・Link の読み）
        v131();       // 1台目の名前・消す・入れ替え・ナビの帯の側・キーボードの上へ寄せる・名乗りの行・直してほしい
        v134();       // 届かない住所の後はすぐ次の住所へ・caps の seen
        v136();       // 住所を決め打ちせずに PC を探す（複数の拠点の網・証明書の値で見分ける）
        wrapAll(a.length > 0 ? a[0] : "pc-remote/testdata");   // 網の道の受け手の包みが Listener を全部回す
        v155();       // 網の候補を並べて叩く（core/Race）
        v137();       // 省電力（view の e・b・電池の見分け・動いていても 10 分触らなければ暗くする）
        v138();       // 同じ PC にいた別のスマホと分かれた知らせ（core/Mates）
        v142();       // USB の口をスマホの中だけに（core/Pump＝スマホの中の口と TLS の socket をつなぐ）
        v145();       // 映す間は画面いっぱい（和紙の余白なし・カメラの穴の所に描くかは ⚙）
        replyHead();  // 縦の返事のパネルの頭の行
        chokeReset(); // PC・網を替えたら音の詰まりを忘れる
        convRoute151();   // 会話のパネルを出せない訳
        v157();       // USB を挿すだけ（USB の先の PC・道の選び・替えるか・字の置き場）
        v158();       // 会話のパネルの「/」の一覧（行の読み・絞り込み・並べ方・送ってよい / の文・Out の gate）
        v159();       // モデル・エフォートと使用量の行・名前・Out の gate
        v160();       // 前のウィンドウが Claude か（fg の行・caps fg）・会話の無い「/」の一覧（slash -）・Out の gate
        v161(a.length > 0 ? a[0] : "pc-remote/testdata");       // 「/」・📎 を縦に 1 列・出ていない時は余白を取らない
        capsWords159(a.length > 0 ? a[0] : "pc-remote/testdata");   // caps の言葉の照らし（実機で見つけた）
        v178();       // 穴の帯の角R回避＋隙間統一（Screen.holeColEven）
        v179();       // 一括連携 Step 1（Out/Link ゲートと受信・cliauth2/sessions 10）
        cliOpts177(); // cli opts・cli new2 は caps が無いサーバーへ送らない
        v179BulkAddr();   // 一括コピーの QR に入れる PC の住所は「今の接続で届いた住所」が先（pickBulkAddr）
        String port = System.getProperty("peer.port");
        if (port != null) peer(Integer.parseInt(port));
        if (port != null) matesPeer(Integer.parseInt(port));   // 本物のサーバーの mates の行を Link が読む
        fixB128(port);   // （担当 B＝つながりと送り）
        if (port != null) audioPeer(Integer.parseInt(port));   // Python の本物のサーバー（偽の音）と突き合わせる（一番後ろ＝サーバーが古くても他の試験は済む）
        System.out.println("NewCoreTest ok（" + n + "）" + (port == null ? "・Python の受け口との試験は省いた" : ""));
    }

    // ---- PC を探す（core/Find）

    static void v138() {
        // 行の読み
        eq("{}", String.valueOf(Mates.parse("-")), "誰もいない");
        eq("{f7=i, x7pro=v}", String.valueOf(Mates.parse("x7pro:v,f7:i")), "名前と役");
        eq("{zf5=vi}", String.valueOf(Mates.parse("zf5:vi")), "映していて操作も");
        for (String bad : new String[]{"", "x7pro", "x7pro:", ":v", "x7pro:x", "a b:v", "x7pro:v,x7pro:i", "x7pro:v,"})
            eq(null, Mates.parse(bad), "形が違う: " + bad);
        // 以前の場面: f7 が自宅で x7pro（映している）と一緒 → 開発へ替えた
        Mates m = new Mates();
        long t = 1000000;
        m.known(t);
        m.mates(map("x7pro", "v"), t + 10);
        eq(0, m.shown(t + 20).size(), "一緒にいる間は出さない");
        m.switched(m.here(), "pc-charlie", "自宅", t + 100);
        eq(0, m.shown(t + 101).size(), "替えた直後（今の PC の並びがまだ）は出さない");
        eq(0, m.shown(t + 101 + Mates.GONE_GRACE_MS).size(), "替えたのは自分＝x7pro を「いない」にしない");
        m.known(t + 300);   // 開発のサーバーの caps（誰もいない＝mates の行は来ない）
        eq(0, m.shown(t + 300 + Mates.SETTLE_MS - 1).size(), "並びを聞いて SETTLE_MS までは出さない（ちらつかない）");
        java.util.List<Mates.Note> l = m.shown(t + 300 + Mates.SETTLE_MS);
        eq(1, l.size(), "残した x7pro を出す");
        eq("x7pro は 自宅 を映したまま", Mates.text(l.get(0)), "文");
        eq("pc-charlie", l.get(0).pcId, "戻す先");
        ok(m.nextChange(t + 300) == Mates.SETTLE_MS, "落ち着くまでの待ち");
        m.mates(map("x7pro", "v"), t + 5000);   // x7pro も開発へ来た
        eq(0, m.shown(t + 5001).size(), "一緒になった＝消す");
        // 前の PC で何もしていないスマホ（-）は残しても出さない（暗くして置いてある等）
        m.switched(map("zf5", "-", "x7pro", "i"), "main", "開発", t + 6000);
        m.known(t + 6000);
        l = m.shown(t + 6000 + Mates.SETTLE_MS);
        eq(1, l.size(), "操作していた x7pro だけ");
        eq("x7pro は 開発 を操作したまま", Mates.text(l.get(0)), "操作の文");
        m.dismiss("x7pro");
        eq(0, m.shown(t + 6000 + Mates.SETTLE_MS).size(), "✕ で消す");
        // 古くなったら消える
        m.switched(map("x7pro", "v"), "main", "開発", t + 10000);
        m.known(t + 10000);
        eq(1, m.shown(t + 10000 + Mates.LEFT_MS - 1).size(), "LEFT_MS までは出す");
        eq(0, m.shown(t + 10000 + Mates.LEFT_MS).size(), "LEFT_MS で消える");
        // 切れている間（down）は「残した」を出さない
        m.switched(map("x7pro", "v"), "main", "開発", t + 20000);
        m.known(t + 20000);
        m.down();
        eq(0, m.shown(t + 30000).size(), "切れている間は出さない");
        m.known(t + 30000);
        eq(1, m.shown(t + 30000 + Mates.SETTLE_MS).size(), "つなぎ直して落ち着いたら出す");
        // 残った側: 操作していた f7 がこの PC からいなくなった（GONE_GRACE_MS の後に出す）
        long g = Mates.GONE_GRACE_MS;
        Mates s = new Mates();
        s.known(t);
        s.mates(map("f7", "i", "zf5", "-"), t + 10);
        s.mates(map("zf5", "-"), t + 20);
        eq(0, s.shown(t + 20 + g - 1).size(), "猶予の間は出さない（道の切り替え・つなぎ直し）");
        ok(s.nextChange(t + 30) == Mates.SETTLE_MS - 30, "まず並びが落ち着くまで");
        ok(s.nextChange(t + 1600) == 20 + g - 1600, "猶予の終わりまでの待ち");
        l = s.shown(t + 20 + g);
        eq(1, l.size(), "いなくなった f7");
        eq("f7（操作していた）がこの PC につながっていません", Mates.text(l.get(0)), "いない文");
        ok(!l.get(0).left, "いない");
        s.mates(map(), t + 40);
        eq(1, s.shown(t + 40 + g).size(), "何もしていない zf5（-）がいなくなっても出さない");
        eq(0, s.shown(t + 20 + Mates.GONE_MS).size(), "GONE_MS で消える");
        // 道の切り替え（USB⇔網）: f7 がいったん消えて猶予の内に戻る＝出さない
        s.mates(map("f7", "i"), t + 100);
        s.mates(map(), t + 200);
        eq(0, s.shown(t + 200 + g - 2).size(), "猶予の内は出さない");
        s.mates(map("f7", "i"), t + 200 + g - 1);
        eq(0, s.shown(t + 200 + g * 2).size(), "猶予の内に戻った＝消えたまま");
        // 映していた x7pro がいなくなった（操作する側にも出す）・映していて操作も（vi）
        s.mates(map("f7", "i", "x7pro", "v", "zf5", "vi"), t + 300);
        s.mates(map("f7", "i"), t + 400);
        l = s.shown(t + 400 + g);
        eq(2, l.size(), "映していた x7pro と zf5");
        eq("x7pro（映していた）がこの PC につながっていません", Mates.text(l.get(1)), "映していた文");
        eq("zf5（映していた）がこの PC につながっていません", Mates.text(l.get(0)), "vi は映していた（同じ時刻は名前の逆順）");
        // 新しい接続（同じ PC へのつなぎ直し・道の切り替え）＝並びを数え直す（前の接続の並びを持ち越さない）
        Mates r = new Mates();
        r.known(t);
        r.mates(map("x7pro", "v"), t + 10);
        r.known(t + 100);   // 新しい接続の caps（その間に x7pro はいなくなり、サーバーは誰もいないので mates を送らない）
        eq("{}", String.valueOf(r.here()), "並びは空から");
        r.switched(r.here(), "main", "開発", t + 200);
        r.known(t + 300);
        eq(0, r.shown(t + 300 + Mates.SETTLE_MS).size(), "古い並びの x7pro を「残した」にしない");
        eq(0, r.shown(t + 300 + g).size(), "つなぎ直しはいなくなったに数えない（並びを聞く前）");
        // mates が caps より先（known の前）に来ても読む
        Mates q = new Mates();
        q.mates(map("x7pro", "v"), t);
        eq("{x7pro=v}", String.valueOf(q.here()), "known の前の mates");
        q.down();   // 切れた（並びは分からない）＝いなくなったにしない
        q.known(t + 100);
        eq(0, q.shown(t + 100 + g).size(), "切れた後は数え直す");
        // 裏へ回ったスマホ（s）がいなくなっても出さない・s を「残した」にもしない
        eq("{f7=s}", String.valueOf(Mates.parse("f7:s")), "役 s");
        Mates b = new Mates();
        b.known(t);
        b.mates(map("f7", "i"), t + 10);
        b.mates(map("f7", "s"), t + 20);   // f7 が rest 1
        b.mates(map(), t + 30);            // サーバーが s で残した後に消した
        eq(0, b.shown(t + 30 + g).size(), "休んで消えた電話は出さない");
        b.mates(map("x7pro", "s"), t + 40);
        b.switched(b.here(), "main", "開発", t + 50);
        b.known(t + 60);
        eq(0, b.shown(t + 60 + Mates.SETTLE_MS).size(), "休んでいる電話を「残した」にしない");
        // 自分の道が切れている間は「いない」を出さない・つなぎ直して（猶予が過ぎていれば）出す
        Mates d = new Mates();
        d.known(t);
        d.mates(map("f7", "i"), t + 10);
        d.mates(map(), t + 20);
        d.down();
        eq(0, d.shown(t + 20 + g).size(), "切れている間は出さない");
        d.known(t + 20 + g);   // つなぎ直した（相手は戻らない＝サーバーは mates を送らない）
        eq(0, d.shown(t + 20 + g + Mates.SETTLE_MS - 1).size(), "つなぎ直して並びを聞くまでは出さない（ちらつかない）");
        eq(1, d.shown(t + 20 + g + Mates.SETTLE_MS).size(), "known は猶予中の知らせを消さない");
        // 替えた後の古い知らせは捨てる（自分が動いた）
        s.mates(map(), t + 900);
        s.switched(map(), "main", "開発", t + 1000);
        eq(0, s.shown(t + 1000 + g * 2).size(), "替えたらいないは捨てる");
    }

    static java.util.Map<String, String> map(String... kv) {
        java.util.Map<String, String> m = new java.util.TreeMap<>();
        for (int i = 0; i + 1 < kv.length; i += 2) m.put(kv[i], kv[i + 1]);
        return m;
    }

    /** 本物のサーバー（tls_peer.py）へ x7pro と zf5 の2本でつなぎ、操作した x7pro の名前と役が zf5 に届く。caps に mates。 */
    static void matesPeer(int port) throws Exception {
        final java.util.List<String> got = java.util.Collections.synchronizedList(new ArrayList<String>());
        final boolean[] capsMates = {false};
        Link a = matesLink(port, "x7pro", 0, null, null);
        Link b = matesLink(port, "zf5", 1, got, capsMates);
        try {
            a.start();
            waitUp(a);
            b.start();
            waitUp(b);
            ok(a.send("move 1 1"), "x7pro が動かす");
            long end = System.currentTimeMillis() + 5000;
            while (System.currentTimeMillis() < end && !got.contains("{x7pro=i}")) Thread.sleep(50);
            eq(true, got.contains("{x7pro=i}"), "zf5 に x7pro の名前と役（操作した）が届く: " + got);
            ok(capsMates[0] && b.matesOk(), "caps に mates");
        } finally {
            a.stop();
            b.stop();
        }
    }

    static void waitUp(Link l) throws InterruptedException {
        long end = System.currentTimeMillis() + 5000;
        while (System.currentTimeMillis() < end && l.state() != Link.State.UP) Thread.sleep(20);
        eq(Link.State.UP, l.state(), "つながる");
    }

    static Link matesLink(int port, final String dev, int first, final java.util.List<String> got, final boolean[] capsMates) {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + first);
        return new Link(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return TEST_PIN;
            }
        }), new Link.Creds() {
            public String dev() {
                return dev;
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void caps(boolean m) {
                if (capsMates != null) capsMates[0] = m;
            }

            public void mates(java.util.Map<String, String> devs) {
                if (got != null) got.add(String.valueOf(devs));
            }
        });
    }

    static void v137() {
        int[] q = {781, 1250, 8438, 7500};
        eq("view 5 app 80 1600 v e", Screen.view(5, "app", 2, "v", 0, false, false, 0, false, 0, null, true, false), "印の無い形は e だけ");
        eq("view 5 app 80 1600 v eb", Screen.view(5, "app", 2, "v", 0, false, false, 0, false, 0, null, true, true), "電池は eb");
        eq("view 5 app 80 1600 v we", Screen.view(5, "app", 2, "v", 0, true, false, 0, false, 0, null, true, false), "w の後に e");
        eq("view 5 app 80 1600 vk wskreb 9 781,1250,8438,7500", Screen.view(5, "app", 2, "vk", 0, true, true, 0, true, 9, q, true, true),
                "印の並びは w s k r e b の順（7つ目と範囲はそのまま）");
        eq("view 5 app 80 1600 v wr 781,1250,8438,7500", Screen.view(5, "app", 2, "v", 0, true, false, 0, false, 0, q, false, true),
                "省電力が切なら b も付けない");
        eq("view 5 app 80 1600", Screen.view(5, "app", 2, null, 0, false, false, 0, false, 0, null, true, true), "JPEG には付けない");
        ok(Screen.onBattery(true, false, 0), "電池・網の道");
        ok(!Screen.onBattery(true, true, 0), "USB は付けない");
        ok(!Screen.onBattery(true, false, 2), "充電中（USB の充電器）");
        ok(!Screen.onBattery(true, false, -1), "分からなければ付けない");
        ok(!Screen.onBattery(false, false, 0), "省電力が切");
        // 動き続けていても、省電力なら最後に触ってから 10 分で暗くする数えを始める（その後 after で暗く）
        Dim d = new Dim();
        d.after = 120000;
        d.wake(0);
        long t = 0;
        boolean dark = false;
        for (t = 1000; t <= Screen.ECO_WATCH_MS + 200000 && !dark; t += 1000) dark = d.tick(t, false, true, Screen.ECO_WATCH_MS);
        ok(dark && t > Screen.ECO_WATCH_MS + 110000 && t <= Screen.ECO_WATCH_MS + 122000, "10 分＋2 分で暗く: " + t);
        // 省電力が切（watch 0）は動いている間いつまでも暗くしない
        Dim e = new Dim();
        e.after = 120000;
        e.wake(0);
        boolean any = false;
        for (t = 1000; t <= 3600000; t += 1000) any |= e.tick(t, false, true, 0);
        ok(!any, "切なら 1 時間動き続けても暗くしない");
        // 触れば数え直す（9 分で触る→そこから 10 分は動いている間暗くしない）
        Dim f = new Dim();
        f.after = 120000;
        f.wake(0);
        any = false;
        for (t = 1000; t <= 1140000; t += 1000) {
            if (t == 540000) {
                f.down(t);
                f.up(t, true);
            }
            any |= f.tick(t, false, true, Screen.ECO_WATCH_MS);
        }
        ok(!any, "9 分で触れば 19 分までは暗くしない");
        // busy（キーボード・⚙）は 10 分を越えても暗くしない（今まで通り）
        Dim g = new Dim();
        g.after = 120000;
        g.wake(0);
        any = false;
        for (t = 1000; t <= 1800000; t += 1000) any |= g.tick(t, true, true, Screen.ECO_WATCH_MS);
        ok(!any, "⚙・キーボードの間は暗くしない");
    }

    /**
     * RemoteService の網の道（wifiLink）の受け手は linkListener(1) を包む＝
     * Link.Listener に受け手を足したら包みにも回しを足さないと、網の道だけ default（何もしない）へ落ちる（以前の会話のパネルがこれ）。
     * Android 抜きで読めないので、元の字の中の包み（wifiLink = new Link( 〜 bt = new BtHid(）に、Listener の受け手の名前が全部あるかを見る。
     */
    /** 返事の無い住所の代わり＝connect で黙って待ち（時間切れで投げる）、閉じれば止まる socket。 */
    static final class Silent extends java.net.Socket {
        private boolean shut;

        @Override
        public void connect(java.net.SocketAddress a, int ms) throws java.io.IOException {
            long end = System.currentTimeMillis() + ms;
            synchronized (this) {
                while (!shut) {
                    long left = end - System.currentTimeMillis();
                    if (left <= 0) throw new java.net.SocketTimeoutException("silent");
                    try {
                        wait(left);
                    } catch (InterruptedException e) {
                        throw new java.io.InterruptedIOException("interrupted");
                    }
                }
            }
            throw new java.net.SocketException("Socket closed");
        }

        @Override
        public synchronized void close() throws java.io.IOException {
            shut = true;
            notifyAll();
            super.close();
        }

        @Override
        public synchronized boolean isClosed() {
            return shut;
        }
    }

    /** 並べて叩く（届かない住所を 2 秒待たずに次の住所でつなぐ・先に始めた方が勝つ・負けた socket は閉じる）。 */
    static void v155() throws Exception {
        final java.net.ServerSocket good = new java.net.ServerSocket(0, 50, java.net.InetAddress.getByName("127.0.0.1"));
        final java.net.ServerSocket good2 = new java.net.ServerSocket(0, 50, java.net.InetAddress.getByName("127.0.0.1"));
        java.net.ServerSocket tmp = new java.net.ServerSocket(0, 50, java.net.InetAddress.getByName("127.0.0.1"));
        final int closedPort = tmp.getLocalPort();
        tmp.close();   // 断られる口
        // 返事の無い住所＝つなぐと黙って待つ socket（Silent・閉じれば止まる＝網の無い台でも揺れない）
        final java.net.SocketAddress hole = new java.net.InetSocketAddress("10.0.41.1", 18777);
        final java.net.SocketAddress refused = new java.net.InetSocketAddress("127.0.0.1", closedPort);
        final java.net.SocketAddress g1 = new java.net.InetSocketAddress("127.0.0.1", good.getLocalPort());
        final java.net.SocketAddress g2 = new java.net.InetSocketAddress("127.0.0.1", good2.getLocalPort());
        try {
            final java.util.List<java.net.Socket> made = new java.util.ArrayList<>();
            class Op implements io.github.kobaaiapps.waai.core.Race.Opener {
                final java.net.SocketAddress[] to;
                final boolean failFirst;

                Op(boolean failFirst, java.net.SocketAddress... to) {
                    this.to = to;
                    this.failFirst = failFirst;
                }

                public java.net.Socket make(int i) throws java.io.IOException {
                    if (failFirst && i == 0) throw new java.io.IOException("lan via vpn");
                    java.net.Socket s = hole.equals(to[i]) ? new Silent() : new java.net.Socket();
                    synchronized (made) {
                        made.add(s);
                    }
                    return s;
                }

                public java.net.SocketAddress to(int i) {
                    return to[i];
                }
            }
            long t0 = System.nanoTime();
            io.github.kobaaiapps.waai.core.Race.Won w = io.github.kobaaiapps.waai.core.Race.first(2, 250, 2000, new Op(false, hole, g1));
            long el = (System.nanoTime() - t0) / 1000000L;
            eq(1, w.i, "1.55: 届かない住所の次の住所でつなぐ");
            ok(el < 1200, "1.55: 届かない住所を 2 秒待たない（" + el + "ms）");
            ok(w.s.isConnected(), "1.55: つないだ socket を返す");
            Thread.sleep(50);
            synchronized (made) {
                ok(made.get(0).isClosed(), "1.55: 負けた（叩いている途中の）socket は閉じる");
            }
            w.s.close();
            made.clear();
            w = io.github.kobaaiapps.waai.core.Race.first(2, 250, 2000, new Op(false, g1, g2));
            eq(0, w.i, "1.55: どちらも届くなら先に始めた（並びの前の）住所");
            Thread.sleep(50);
            synchronized (made) {
                eq(1, made.size(), "1.55: 先の住所がずらす間の内に届けば、次の住所は叩かない（socket を作らない）");
            }
            w.s.close();
            made.clear();
            w = io.github.kobaaiapps.waai.core.Race.first(3, 100, 2000, new Op(false, hole, hole, g1));
            eq(2, w.i, "1.55: 黙る住所が 2 つ続いても 3 つ目で届く");
            Thread.sleep(50);
            synchronized (made) {
                ok(made.get(0).isClosed() && made.get(1).isClosed(), "1.55: 叩いている途中の 2 つは閉じる");
            }
            w.s.close();
            t0 = System.nanoTime();
            w = io.github.kobaaiapps.waai.core.Race.first(2, 1500, 2000, new Op(false, refused, g1));
            el = (System.nanoTime() - t0) / 1000000L;
            eq(1, w.i, "1.55: 断られた住所の次");
            ok(el < 1000, "1.55: 始めた番が全部だめなら間を待たずに次を始める（" + el + "ms）");
            w.s.close();
            w = io.github.kobaaiapps.waai.core.Race.first(2, 250, 2000, new Op(true, g2, g1));
            eq(1, w.i, "1.55: socket を作れない番（VPN を通る住所）は飛ばす");
            w.s.close();
            String why = null;
            t0 = System.nanoTime();
            try {
                io.github.kobaaiapps.waai.core.Race.first(2, 250, 2000, new Op(false, refused, refused));
            } catch (java.io.IOException e) {
                why = String.valueOf(e.getMessage());
            }
            el = (System.nanoTime() - t0) / 1000000L;
            ok(why != null, "1.55: 全部だめなら投げる");
            ok(el < 1000, "1.55: 全部すぐ断られたらすぐ終える（" + el + "ms）");
            why = null;
            try {
                io.github.kobaaiapps.waai.core.Race.first(0, 250, 2000, new Op(false));
            } catch (java.io.IOException e) {
                why = e.getMessage();
            }
            eq("no route", why, "1.55: 候補なし");
            final Thread me = Thread.currentThread();
            Thread stopper = new Thread(new Runnable() { public void run() {
                try {
                    Thread.sleep(150);
                } catch (InterruptedException ignored) {
                }
                me.interrupt();
            }});
            stopper.start();
            why = null;
            t0 = System.nanoTime();
            made.clear();
            try {
                io.github.kobaaiapps.waai.core.Race.first(2, 250, 2000, new Op(false, hole, hole));
            } catch (java.io.IOException e) {
                why = e.getMessage();
            }
            el = (System.nanoTime() - t0) / 1000000L;
            while (stopper.isAlive()) {   // 割り込みが届き終えてから消す（次の試験へ割り込みを残さない）
                try {
                    stopper.join();
                } catch (InterruptedException ignored) {
                }
            }
            Thread.interrupted();
            Thread.sleep(50);
            synchronized (made) {
                boolean all = true;
                for (java.net.Socket s : made) all &= s.isClosed();
                ok(all, "1.55: 止めたら叩いている socket を全部閉じる");
            }
            eq("stopped", why, "1.55: 止められたら（Link の stop）待たずに止める");
            ok(el < 1000, "1.55: 止めるのは早い（" + el + "ms）");
        } finally {
            good.close();
            good2.close();
        }
    }

    static void wrapAll(String testdata) throws java.io.IOException {
        java.io.File root = new java.io.File(testdata).getAbsoluteFile().getParentFile().getParentFile();
        java.io.File f = new java.io.File(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteService.java");
        String src = new String(java.nio.file.Files.readAllBytes(f.toPath()), java.nio.charset.StandardCharsets.UTF_8);
        int s = src.indexOf("wifiLink = new Link("), e = src.indexOf("bt = new BtHid(", s);
        ok(s > 0 && e > s, "網の道の受け手の包みを見つける");
        String wrap = src.substring(s, e);
        java.util.Set<String> miss = new java.util.TreeSet<>();
        for (java.lang.reflect.Method m : Link.Listener.class.getMethods()) {
            if (!wrap.contains("public void " + m.getName() + "(")) miss.add(m.getName());
        }
        eq("[]", miss.toString(), "網の道の受け手の包みは Listener の受け手を全部中へ回す（抜けると網の道だけ来ない）");
    }

    static void v136() {
        if (noLan("v136")) return;
        java.util.List<Addrs.Cand> known = java.util.Arrays.asList(new Addrs.Cand("wifi", "10.0.132.101"),
                new Addrs.Cand("ts", "100.64.0.14"), new Addrs.Cand("wifi", "10.0.0.5"));
        eq("[10.0.41., 10.0.132.]", io.github.kobaaiapps.waai.core.Find.nets(known, "10.0.41.52").toString(), "電話の網が先・もう一方の拠点も");
        eq("[10.0.132., 10.0.41.]", io.github.kobaaiapps.waai.core.Find.nets(known, "10.0.132.9").toString(), "家にいれば家が先");
        eq("[]", io.github.kobaaiapps.waai.core.Find.nets(known, "172.16.1.20").toString(), "家・工場の網にいない電話は叩かない（喫茶店など）");
        eq("[]", io.github.kobaaiapps.waai.core.Find.nets(known, null).toString(), "Wi-Fi が無ければ叩かない");
        eq(null, io.github.kobaaiapps.waai.core.Find.ours("10.0.101.5"), "似た頭は家・工場でない");
        java.util.List<String> h = io.github.kobaaiapps.waai.core.Find.hosts(java.util.Arrays.asList("10.0.41.", "10.0.132."),
                "10.0.41.52", java.util.Collections.singleton("10.0.41.19"));
        eq(254 * 2 - 2, h.size(), "電話自身と知っている住所を除いた .1〜.254");
        eq("10.0.41.1", h.get(0), "電話の網から");
        eq("10.0.132.254", h.get(h.size() - 1), "もう一方の拠点は後");
        ok(!h.contains("10.0.41.52") && !h.contains("10.0.41.19") && !h.contains("10.0.41.0") && !h.contains("10.0.41.255"),
                "自分・知っている住所・網と放送の住所は叩かない");
        // 当たり（証明書の値が合う所）は 1 つだけ・別のサーバー（値が違う）は外れ
        final java.util.concurrent.atomic.AtomicInteger tried = new java.util.concurrent.atomic.AtomicInteger();
        String got = io.github.kobaaiapps.waai.core.Find.scan(h, new io.github.kobaaiapps.waai.core.Find.Probe() {
            public boolean hit(String ip) {
                tried.incrementAndGet();
                return ip.equals("10.0.132.77");
            }
        }, 16, 5000, null);
        eq("10.0.132.77", got, "証明書の値の合う住所を返す");
        ok(tried.get() <= h.size(), "叩くのは並びの分まで");
        eq(null, io.github.kobaaiapps.waai.core.Find.scan(h, new io.github.kobaaiapps.waai.core.Find.Probe() {
            public boolean hit(String ip) {
                if (ip.endsWith(".3")) throw new RuntimeException("x");
                return false;
            }
        }, 16, 5000, null), "見つからなければ null（試しの例外は外れ）");
        long t0 = System.nanoTime();
        eq(null, io.github.kobaaiapps.waai.core.Find.scan(h, new io.github.kobaaiapps.waai.core.Find.Probe() {
            public boolean hit(String ip) {
                try {
                    Thread.sleep(100);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                return false;
            }
        }, 4, 300, null), "持ち時間を過ぎたら止める");
        ok((System.nanoTime() - t0) / 1000000L < 1500, "持ち時間で返る");
        final boolean[] stop = {false};
        final java.util.concurrent.atomic.AtomicInteger after = new java.util.concurrent.atomic.AtomicInteger();
        io.github.kobaaiapps.waai.core.Find.scan(h, new io.github.kobaaiapps.waai.core.Find.Probe() {
            public boolean hit(String ip) {
                if (stop[0]) after.incrementAndGet();
                stop[0] = true;
                return false;
            }
        }, 1, 5000, new io.github.kobaaiapps.waai.core.Find.Stop() {
            public boolean stopped() {
                return stop[0];
            }
        });
        eq(0, after.get(), "相手・網が替わったら止める");
        // 網の印（頭と DNS）・探してよいのは鍵の通った網の印か、知っている候補が同じ /24 にある時だけ
        String fm = io.github.kobaaiapps.waai.core.Find.mark("10.0.41.52", java.util.Arrays.asList("10.0.41.5", "10.0.41.3", "x", "10.0.41.5"));
        eq("10.0.41.,10.0.41.3,10.0.41.5", fm, "印は頭と DNS（並べ替え・重なりと形の違う物を除く）");
        eq(null, io.github.kobaaiapps.waai.core.Find.mark("172.16.1.9", null), "家・工場の頭でない網は印なし");
        String other = io.github.kobaaiapps.waai.core.Find.mark("10.0.41.40", java.util.Arrays.asList("10.0.41.1"));
        java.util.List<Addrs.Cand> far = java.util.Arrays.asList(new Addrs.Cand("wifi", "10.0.132.101"));
        ok(!io.github.kobaaiapps.waai.core.Find.allowed(other, java.util.Arrays.asList(fm), far, "10.0.41.40"), "よその同じ頭の網（DNS が違う）は叩かない");
        ok(io.github.kobaaiapps.waai.core.Find.allowed(fm, java.util.Arrays.asList(fm), far, "10.0.41.52"), "鍵の通った網の印なら探す");
        ok(io.github.kobaaiapps.waai.core.Find.allowed(other, null, java.util.Arrays.asList(new Addrs.Cand("wifi", "10.0.41.19")), "10.0.41.40"),
                "知っている候補が同じ /24 なら探す（覚える前・版を上げた直後）");
        ok(!io.github.kobaaiapps.waai.core.Find.allowed(null, java.util.Arrays.asList(fm), far, null), "印が無ければ探さない");
        // 実際の候補（PcStore.told の形＝両拠点の住所と Tailscale）を持ち、印の違う同じ頭の網
        java.util.List<Addrs.Cand> both = Addrs.load("wifi=10.0.41.25;wifi=10.0.132.101;ts=100.64.0.14");
        ok(!io.github.kobaaiapps.waai.core.Find.allowed(other, java.util.Arrays.asList(fm), both, "10.0.41.40"),
                "工場の印を覚えた後は、同じ /24 の候補があっても印の違う網は叩かない");
        ok(io.github.kobaaiapps.waai.core.Find.allowed(fm, java.util.Arrays.asList(fm), both, "10.0.41.52"), "工場の印の網は探す");
        String home = io.github.kobaaiapps.waai.core.Find.mark("10.0.132.9", java.util.Arrays.asList("10.0.132.2"));
        ok(io.github.kobaaiapps.waai.core.Find.allowed(home, java.util.Arrays.asList(fm), both, "10.0.132.9"),
                "家の印をまだ覚えていない＝家は /24 の候補で立ち上げる");
        String saved = null;
        for (int i = 0; i < 10; i++) saved = io.github.kobaaiapps.waai.core.Find.remember(saved, "m" + i, 8);
        saved = io.github.kobaaiapps.waai.core.Find.remember(saved, "m5", 8);
        eq("[m2, m3, m4, m6, m7, m8, m9, m5]", io.github.kobaaiapps.waai.core.Find.marks(saved).toString(), "印は 8 件まで・使った物は後ろへ");
        eq(30000L, io.github.kobaaiapps.waai.core.Find.gapMs(0), "1 回目の後は 30 秒");
        eq(300000L, io.github.kobaaiapps.waai.core.Find.gapMs(9), "5 分より延ばさない");
        try {
            findOpen(h);
        } catch (Exception e) {
            throw new AssertionError(e);
        }
    }

    /** 網に結べない（Tailscale の間の EPERM）時も、結ばずに叩いて探せる・叩けなかった時は訳を言う。 */
    static void findOpen(java.util.List<String> h) throws Exception {
        final io.github.kobaaiapps.waai.core.Find.Bind eperm = new io.github.kobaaiapps.waai.core.Find.Bind() {
            public void bind(java.net.Socket s) throws java.io.IOException {
                throw new java.io.IOException("Binding socket to network 246 failed: EPERM (Operation not permitted)");
            }
        };
        final java.util.concurrent.atomic.AtomicInteger binds = new java.util.concurrent.atomic.AtomicInteger();
        final io.github.kobaaiapps.waai.core.Find.Bind okBind = new io.github.kobaaiapps.waai.core.Find.Bind() {
            public void bind(java.net.Socket s) {
                binds.incrementAndGet();
            }
        };
        final java.util.concurrent.atomic.AtomicInteger asked = new java.util.concurrent.atomic.AtomicInteger();
        final io.github.kobaaiapps.waai.core.Find.Gate lan = new io.github.kobaaiapps.waai.core.Find.Gate() {
            public String refuse() {
                asked.incrementAndGet();
                return null;
            }
        };
        // 以前のスマホの形: 結べないが結ばない道は Wi-Fi へ出る＝全部叩いて見つける（前は 505 か所とも投げて 60ms で「見つからない」）
        final io.github.kobaaiapps.waai.core.Find.Tally t = new io.github.kobaaiapps.waai.core.Find.Tally();
        final java.util.concurrent.atomic.AtomicInteger dialed = new java.util.concurrent.atomic.AtomicInteger();
        String got = io.github.kobaaiapps.waai.core.Find.scan(h, new io.github.kobaaiapps.waai.core.Find.Probe() {
            public boolean hit(String ip) {
                try (java.net.Socket s = io.github.kobaaiapps.waai.core.Find.open(eperm, lan, t)) {
                    ok(!s.isClosed() && !s.isConnected(), "結べない時は結ばない新しい Socket を返す（閉じていない）");
                    dialed.incrementAndGet();
                    return ip.equals("10.0.132.101");
                } catch (java.io.IOException e) {
                    return false;
                }
            }
        }, 32, 5000, null);
        eq("10.0.132.101", got, "網に結べなくても結ばずに叩いて見つける（32 本並べて）");
        eq(dialed.get(), t.tried(), "叩いた数を数える");
        ok(t.says(h.size()).contains("ネットワークに結べず指定なしで（Binding socket to network 246 failed: EPERM"), "結べない訳は記録に 1 回（数と一緒に）: " + t.says(h.size()));
        // 結べる網はそのまま結ぶ（以前のモバイル回線へ流れない守り）
        io.github.kobaaiapps.waai.core.Find.Tally tb = new io.github.kobaaiapps.waai.core.Find.Tally();
        int before = asked.get();
        io.github.kobaaiapps.waai.core.Find.open(okBind, lan, tb).close();
        eq(1, binds.get(), "結べる時は結ぶ");
        eq(before, asked.get(), "結べた時は結ばない道の出口を聞かない（ふだんのつなぎを遅くしない）");
        eq("1 / 3 か所へ接続を試した", tb.says(3), "結べた時の記録");
        // 結ばない道がスマホの VPN・モバイル回線を通る・網が替わった住所は叩かない
        final io.github.kobaaiapps.waai.core.Find.Gate vpn = new io.github.kobaaiapps.waai.core.Find.Gate() {
            public String refuse() {
                return "結ばない道が電話の VPN（Tailscale のサブネット）を通る";
            }
        };
        io.github.kobaaiapps.waai.core.Find.Tally tv = new io.github.kobaaiapps.waai.core.Find.Tally();
        boolean threw = false;
        try {
            io.github.kobaaiapps.waai.core.Find.open(eperm, vpn, tv);
        } catch (java.io.IOException e) {
            threw = true;
        }
        ok(threw, "VPN を通る住所は叩かない");
        eq(0, tv.tried(), "飛ばした住所は叩いた数に入れない");
        String sv = tv.says(505);
        eq("1 か所も接続を試せなかった（505 か所のうち・ネットワークに結べない: Binding socket to network 246 failed: EPERM (Operation not permitted)"
                + "・1 か所は経路を指定しても試せない＝飛ばした: 結ばない道が電話の VPN（Tailscale のサブネット）を通る）", sv,
                "1 か所も叩けなかった時は「見つからない」でなく訳");
        // 叩いた・結ばずに叩いた・飛ばしたが混ざった時の言葉
        io.github.kobaaiapps.waai.core.Find.Tally tm = new io.github.kobaaiapps.waai.core.Find.Tally();
        io.github.kobaaiapps.waai.core.Find.open(okBind, lan, tm).close();
        io.github.kobaaiapps.waai.core.Find.open(eperm, lan, tm).close();
        try {
            io.github.kobaaiapps.waai.core.Find.open(eperm, vpn, tm);
        } catch (java.io.IOException ignored) {
        }
        eq("2 / 9 か所へ接続を試した・うち 1 か所はネットワークに結べず指定なしで（Binding socket to network 246 failed: EPERM (Operation not permitted)）"
                + "・1 か所は飛ばした（結ばない道が電話の VPN（Tailscale のサブネット）を通る）", tm.says(9), "混ざった時の記録");
        // 結べなかった最初の Socket は閉じる
        final java.net.Socket[] first = new java.net.Socket[1];
        io.github.kobaaiapps.waai.core.Find.open(new io.github.kobaaiapps.waai.core.Find.Bind() {
            public void bind(java.net.Socket s) throws java.io.IOException {
                first[0] = s;
                throw new java.io.IOException("EPERM");
            }
        }, lan, null).close();
        ok(first[0].isClosed(), "結べなかった Socket は閉じる");
        // 出口の判定（結ばない UDP の connect で選ばれたスマホの側の住所）
        eq(null, io.github.kobaaiapps.waai.core.Find.exitWhy("10.0.132.57", "10.0.132.57"), "Wi-Fi から出るなら叩く");
        eq("経路を指定しない接続の出口が Wi-Fi でない（100.64.0.7）", io.github.kobaaiapps.waai.core.Find.exitWhy("100.64.0.7", "10.0.132.57"),
                "Tailscale の口から出るなら叩かない");
        eq("経路を指定しない接続の出口が Wi-Fi でない（10.0.0.2）", io.github.kobaaiapps.waai.core.Find.exitWhy("10.0.0.2", "10.0.41.22"),
                "ほかの VPN（gnirehtet）・モバイル回線から出るなら叩かない");
        eq(null, io.github.kobaaiapps.waai.core.Find.exitWhy("0.0.0.0", "10.0.41.22"), "出口が分からない時は VPN の経路の表に任せる");
        eq(null, io.github.kobaaiapps.waai.core.Find.exitWhy("::ffff:10.0.41.22", "10.0.41.22"), "IPv4 を IPv6 の形で返されても Wi-Fi と分かる");
        eq("Wi-Fi のアドレスが無い", io.github.kobaaiapps.waai.core.Find.exitWhy("10.0.41.22", null), "Wi-Fi の住所が無ければ叩かない");
        // Tailscale の候補（gate が null）は結べなくても飛ばさない
        io.github.kobaaiapps.waai.core.Find.Tally tt = new io.github.kobaaiapps.waai.core.Find.Tally();
        io.github.kobaaiapps.waai.core.Find.open(eperm, null, tt).close();
        eq(1, tt.tried(), "Tailscale の候補は結べなくても結ばずに叩く");
        // USB（bind が null）は結ばない・数えない
        io.github.kobaaiapps.waai.core.Find.Tally tu = new io.github.kobaaiapps.waai.core.Find.Tally();
        io.github.kobaaiapps.waai.core.Find.open(null, null, tu).close();
        eq(0, tu.tried(), "USB の試しは数えない");
        eq("1 か所も接続を試せなかった（0 か所のうち・始める前にやめた）", tu.says(0), "何もしなかった時");
        // 結べないのが Android の実行時の例外でも同じ（前の reach も RuntimeException を拾っていた）
        io.github.kobaaiapps.waai.core.Find.Tally tr = new io.github.kobaaiapps.waai.core.Find.Tally();
        io.github.kobaaiapps.waai.core.Find.open(new io.github.kobaaiapps.waai.core.Find.Bind() {
            public void bind(java.net.Socket s) {
                throw new SecurityException("no");
            }
        }, lan, tr).close();
        eq(1, tr.tried(), "実行時の例外でも結ばずに叩く");
    }

    // ---- 動画（行と二進の読み手・vframe の頭・溜め場所）・帯の下の範囲（5c）・説明の字の折り返し

    static final class K implements Screen.Kind {
        final String name;
        final boolean v, k;
        boolean still;

        K(String name, boolean v, boolean k) {
            this.name = name;
            this.v = v;
            this.k = k;
        }

        static K still(String name) {
            K t = new K(name, false, false);
            t.still = true;
            return t;
        }

        public boolean still() {
            return still;
        }

        public long id() {
            String d = name.replaceAll("\\D", "");
            return d.isEmpty() ? 0 : Long.parseLong(d);
        }

        public boolean video() {
            return v;
        }

        public boolean key() {
            return k;
        }
    }

    static String drain(Screen.FrameQ<K> q) throws InterruptedException {
        StringBuilder sb = new StringBuilder();
        K k;
        while ((k = q.take(0)) != null) sb.append(k.name).append(' ');
        return sb.toString().trim();
    }

    // ---- Bluetooth が戻った時の離し直し・通知の無い報告・上の道の試しの間・網の道の見切り・TLS の試し

    static void fixB128(String peerPort) throws Exception {
        btBack128();
        newline129();
        muted128();
        probe128();
        netRound128();
        if (peerPort != null) reachTls128(Integer.parseInt(peerPort));
    }

    static Out.Runner run128() {
        return new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        };
    }

    static Out.Clock clock128(final long[] now) {
        return new Out.Clock() {
            public long now() {
                return now[0];
            }
        };
    }

    /** 会話のパネルを出せない訳（パネルの下の字・logcat）。 */
    /** USB の先の PC・道の選び・挿した時に替えるか・字の置き場。 */
    static void v157() {
        String pinA = "aa".repeat(32), pinB = "bb".repeat(32), pinC = "cc".repeat(32);
        PcStore.Main main = new PcStore.Main("pc-alpha", "開発", "x7pro", "11".repeat(32), 18777, pinA, null, null, null);
        PcStore.Pc bravo = new PcStore.Pc("pc-bravo", "加工", "x7pro", "22".repeat(32), 18777, pinB, null, null, null);
        java.util.List<PcStore.Pc> l = java.util.Collections.singletonList(bravo);
        // 知らせ（host・証明書の値・番号）がカードと合うか＝known の答え
        eq("main x7pro", String.join(" ", UsbPick.known(main, l, "pc-alpha", pinA, 18777)), "1台目");
        eq("pc-bravo x7pro", String.join(" ", UsbPick.known(main, l, "pc-bravo", pinB, 18777)), "2台目の並び");
        eq(null, UsbPick.known(main, l, "pc-bravo", pinC, 18777), "証明書を作り直した PC＝none（PC が新しい鍵を出す）");
        eq(null, UsbPick.known(main, l, "pc-bravo", pinB, 18778), "番号が違う＝none");
        eq(null, UsbPick.known(main, l, "pc-charlie", pinC, 18777), "知らない PC＝none");
        eq(null, UsbPick.known(main, l, "pc-alpha", pinB, 18777), "1台目の id で別の証明書＝none（2台目の札へは落ちない）");
        PcStore.Main anon = new PcStore.Main(null, null, "x7pro", "11".repeat(32), 18777, pinA, null, null, null);
        eq("main x7pro", String.join(" ", UsbPick.known(anon, l, "pc-alpha", pinA, 18777)), "名前の分からない古い1台目は証明書の値で");
        eq(null, UsbPick.known(PcStore.EMPTY, java.util.Collections.<PcStore.Pc>emptyList(), "pc-alpha", pinA, 18777), "初めての電話＝none");
        // 印 → カードの id
        eq("main", UsbPick.resolve("main", main, l), "1台目の印");
        eq("main", UsbPick.resolve("pc-alpha", main, l), "1台目の id でも 1台目");
        eq("pc-bravo", UsbPick.resolve("pc-bravo", main, l), "2台目");
        eq(null, UsbPick.resolve("gone-pc", main, l), "札の無い id＝分からない（1台目扱い＝1.56 まで通り）");
        eq(null, UsbPick.resolve(null, main, l), "印なし");
        eq(null, UsbPick.pc("main", l), "1台目の札は null");
        eq(bravo, UsbPick.pc("pc-bravo", l), "2台目の札");
        // USB の先が今の相手でないか（cur＝null は 1台目）
        ok(!UsbPick.other(null, null, l), "印なし・1台目＝1.56 まで通り USB は 1台目");
        ok(UsbPick.other("pc-bravo", null, l), "印なしで 2台目＝USB は使わない（1.56 まで通り）");
        ok(!UsbPick.other("pc-bravo", "pc-bravo", l), "USB の先が今の 2台目＝USB を使う");
        ok(UsbPick.other(null, "pc-bravo", l), "今は 1台目・USB の先は 2台目＝USB を使わない（入力が別の PC へ飛ばない・重要4）");
        ok(!UsbPick.other(null, "gone-pc", l), "消した札の印＝1台目扱い");
        // 挿した時に替えるか
        eq(UsbPick.Act.SWITCH, UsbPick.decide(null, "pc-bravo", true, 100000, Long.MIN_VALUE / 2, false), "挿した PC へ替える");
        eq(UsbPick.Act.NONE, UsbPick.decide("pc-bravo", "pc-bravo", true, 100000, Long.MIN_VALUE / 2, false), "もうその PC");
        eq(UsbPick.Act.NONE, UsbPick.decide(null, "main", true, 100000, Long.MIN_VALUE / 2, false), "1台目のまま（main と null は同じ）");
        eq(UsbPick.Act.ASK, UsbPick.decide(null, "pc-bravo", true, 100000, Long.MIN_VALUE / 2, true), "映している・書いている間は聞く");
        eq(UsbPick.Act.NONE, UsbPick.decide(null, "pc-bravo", false, 100000, Long.MIN_VALUE / 2, false), "⚙ で切");
        eq(UsbPick.Act.NONE, UsbPick.decide(null, "pc-bravo", true, 100000, 100000 - UsbPick.MANUAL_MS + 1, false), "手で選んで 1 分の内");
        eq(UsbPick.Act.SWITCH, UsbPick.decide(null, "pc-bravo", true, 100000, 100000 - UsbPick.MANUAL_MS, false), "1 分過ぎた");
        eq(UsbPick.Act.NONE, UsbPick.decide(null, null, true, 100000, Long.MIN_VALUE / 2, false), "印なし");
        // 道の選び: USB の先が今の 2台目なら USB を使う・Bluetooth は 1台目の時だけ
        Router r = new Router();
        Router.Status s = st(false, true, true);
        s.otherPc = true;
        s.usbOther = false;
        eq(Out.Route.USB, r.decide(0, Router.Mode.AUTO, s), "USB の先の 2台目は USB から");
        eq(Out.Route.WIFI, r.decide(6000, Router.Mode.AUTO, s), "USB が届かない（抜いた）＝網の道へ（Bluetooth へは降りない）");
        Router.Status up = st(true, true, true);
        up.otherPc = true;
        up.usbOther = false;
        up.usbProbe = true;
        eq(Out.Route.USB, r.decide(30000, Router.Mode.AUTO, up), "網の道の途中で USB に届いた＝上へ");
        Router.Status gone = st(true, true, true);
        gone.otherPc = true;
        gone.usbOther = true;
        eq(Out.Route.WIFI, r.decide(31000, Router.Mode.AUTO, gone), "USB の先が別の PC になった＝押していても網の道へ");
        ok(r.why().contains("USB の先は別の PC"), "訳（" + r.why() + "）");
        Router rf = new Router();
        Router.Status fx = st(false, true, true);
        fx.otherPc = true;
        fx.usbOther = false;
        eq(Out.Route.USB, rf.decide(0, Router.Mode.USB, fx), "USB に固定＝USB の先の 2台目なら USB");
        eq(Out.Route.WIFI, new Router().decide(0, Router.Mode.BT, fx), "Bluetooth に固定でも 2台目は網の道");
        Router.Status m1 = st(false, true, true);
        m1.usbOther = true;   // 1台目なのに USB の先が 2台目
        Router rm = new Router();
        eq(Out.Route.WIFI, rm.decide(0, Router.Mode.AUTO, m1), "1台目を見ていて USB の先が別の PC＝USB を使わない");
        Router.Status m2 = st(false, false, true);
        m2.usbOther = true;
        eq(Out.Route.BT, new Router().decide(0, Router.Mode.AUTO, m2), "1台目は Bluetooth なら使える");
        // エージェントの会話の印 f（その会話へもファイル）
        String la = "local_00000000-0000-0000-0000-00000000000a", lb = "local_00000000-0000-0000-0000-00000000000b";
        java.util.List<io.github.kobaaiapps.waai.core.Conv.Item> it = io.github.kobaaiapps.waai.core.Conv.sessions(
                "sessions " + la + ",.,5,af,- " + lb + ",.,5,a,-");
        ok(it != null && it.size() == 2, "印 f の一覧を読む");
        ok(it.get(0).agent && it.get(0).files, "印 af＝エージェントの会話・ファイルを送れる");
        ok(it.get(1).agent && !it.get(1).files, "印 a だけ＝送れない");
        eq(null, io.github.kobaaiapps.waai.core.Conv.sessions("sessions " + la + ",.,5,fa,-"), "印の順が違う＝捨てる");
        // 字の置き場（設計 4-3）: 名前つきの値・無いキーはキーのまま・連結しない
        eq("USB の PC「加工」へ替えました", Msg.t("usb.switched", "pc", "加工"), "名前つきの値");
        eq("no.such.key", Msg.t("no.such.key"), "無いキーはキーのまま");
        for (String k : new String[] {"usb.back", "usb.ask", "usb.go", "usb.added.title", "usb.added.body", "usb.set.auto", "usb.set.auto.info", "usb.set.about"}) {
            ok(!Msg.t(k, "pc", "加工").equals(k) && !Msg.t(k, "pc", "加工").contains("{"), "キー " + k);
        }
    }

    static String b64u(String s) {
        String e = Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
        return e.isEmpty() ? "." : e;
    }

    // ---- 会話のパネルの「/」の一覧（core/Slash・Out の gate）
    static void v158() {
        String lid = "local_0000000a-0000-4000-8000-00000000000a";
        eq("slash " + lid + " -", io.github.kobaaiapps.waai.core.Slash.ask(lid, null), "初めて聞く＝印なし");
        eq("slash " + lid + " 0123456789", io.github.kobaaiapps.waai.core.Slash.ask(lid, "0123456789"), "前に受けた印");
        eq("slash " + lid + " -", io.github.kobaaiapps.waai.core.Slash.ask(lid, "x y"), "崩れた印は送らない");
        eq(null, io.github.kobaaiapps.waai.core.Slash.ask("local_x y", null), "会話の番号の形が違えば送らない");
        String line = "slash " + lid + " 0123456789 handoff," + b64u("次のセッションへ引き継ぐ。") + "," + b64u("次のセッションへ引き継いで /handoff")
                + ",u grilling," + b64u("計画を詰める。") + "," + b64u("詰めて 突っ込んで") + ",u left-all,.,.,p compact," + b64u("会話を縮める（組み込み）") + ",.,b";
        io.github.kobaaiapps.waai.core.Slash.Got g = io.github.kobaaiapps.waai.core.Slash.parse(line);
        ok(g != null && g.items.size() == 4, "一覧を読む");
        eq("0123456789", g.sig, "印");
        eq("詰めて 突っ込んで", g.items.get(1).keys, "引き金の言葉");
        eq("", g.items.get(2).head, "空の頭は . ");
        eq('p', g.items.get(2).kind, "作業場所のスキル");
        io.github.kobaaiapps.waai.core.Slash.Got same = io.github.kobaaiapps.waai.core.Slash.parse("slash " + lid + " 0123456789 =");
        ok(same != null && same.items == null && "0123456789".equals(same.sig), "= は前と同じ（中身なし）");
        io.github.kobaaiapps.waai.core.Slash.Got none = io.github.kobaaiapps.waai.core.Slash.parse("slash " + lid + " - -");
        ok(none != null && none.items.isEmpty() && none.sig == null, "- - は出さない（エージェントの会話・読めない）");
        for (String bad : new String[]{"slash " + lid + " 0123456789", "slash x 0123456789 =", "slash " + lid + " zz =",
                "slash " + lid + " 0123456789 a,b,c", "slash " + lid + " 0123456789 -x,.,.,u", "slash " + lid + " 0123456789 a,.,.,z",
                "slash " + lid + " 0123456789 a,!!,.,u", "slash " + lid + " - =", "slashx " + lid + " 0123456789 ="})
            eq(null, io.github.kobaaiapps.waai.core.Slash.parse(bad), "形が違えば捨てる: " + bad);
        // 欄の字 → 絞り込む言葉（空白を打ったら閉じる）
        eq("", io.github.kobaaiapps.waai.core.Slash.query("/"), "/ だけ＝全部");
        eq("han", io.github.kobaaiapps.waai.core.Slash.query("/han"), "打ち進めて絞る");
        eq("詰め", io.github.kobaaiapps.waai.core.Slash.query("／詰め"), "全角の ／ も開く（日本語の鍵盤）");
        eq(null, io.github.kobaaiapps.waai.core.Slash.query("/handoff 続き"), "名前の後に空白＝閉じる（引数を打っている）");
        eq(null, io.github.kobaaiapps.waai.core.Slash.query("はい"), "頭が / でない");
        eq(null, io.github.kobaaiapps.waai.core.Slash.query(""), "空");
        eq("/handoff ", io.github.kobaaiapps.waai.core.Slash.fill("handoff"), "選ぶと「/名前 」");
        // 送ってよい / の文
        ok(io.github.kobaaiapps.waai.core.Slash.ok("/handoff", g.items) && io.github.kobaaiapps.waai.core.Slash.ok("/handoff 経理の分", g.items)
                && io.github.kobaaiapps.waai.core.Slash.ok(" /compact\n", g.items) && io.github.kobaaiapps.waai.core.Slash.ok("/handoff　経理だけ", g.items)
                && io.github.kobaaiapps.waai.core.Slash.ok("/handoff\t続き", g.items), "一覧にある名前は送る（全角の空白・タブの区切りも）");
        ok(!io.github.kobaaiapps.waai.core.Slash.ok("/clear", g.items) && !io.github.kobaaiapps.waai.core.Slash.ok("/handoffx", g.items)
                && !io.github.kobaaiapps.waai.core.Slash.ok("／handoff", g.items) && !io.github.kobaaiapps.waai.core.Slash.ok("@handoff", g.items)
                && !io.github.kobaaiapps.waai.core.Slash.ok("/handoff", null) && !io.github.kobaaiapps.waai.core.Slash.ok("handoff", g.items),
                "一覧に無い名前・全角・まだ一覧の無い時は送らない");
        // 並べ方（名前の頭 → 名前に含む → 説明 → 合わない物は出さない・同じ段は使った重み）
        long now = 20000L * 24 * 3600 * 1000;   // 2024 年ごろの時刻（30 日前も正の数）
        java.util.Map<String, long[]> use = new java.util.LinkedHashMap<>();
        eq("[compact, grilling, handoff, left-all]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "", use, now)), "使っていない＝名前の順");
        io.github.kobaaiapps.waai.core.Slash.used(use, "left-all", now);
        io.github.kobaaiapps.waai.core.Slash.used(use, "grilling", now - 30L * 24 * 3600 * 1000);
        io.github.kobaaiapps.waai.core.Slash.used(use, "grilling", now - 30L * 24 * 3600 * 1000);
        eq("[left-all, grilling, compact, handoff]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "", use, now)),
                "最近使った物が先（30 日前の 2 回より今日の 1 回）");
        eq("[handoff]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "HAN", use, now)), "大文字小文字は見ない");
        eq("[grilling]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "詰め", use, now)), "日本語の引き金の言葉でも絞る");
        eq("[left-all, grilling]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "l", use, now)),
                "名前の頭（left-all）→ 名前に含む（grilling）の段・どこにも無い物は出さない");
        eq("[handoff]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "引き継", use, now)), "説明（頭）で絞る");
        eq("[]", names(io.github.kobaaiapps.waai.core.Slash.rank(g.items, "zzz", use, now)), "合わなければ空");
        // 覚える字（名前に : を含むスキルも）
        io.github.kobaaiapps.waai.core.Slash.used(use, "anthropic-skills:docx", now);
        java.util.Map<String, long[]> back = io.github.kobaaiapps.waai.core.Slash.loadUse(io.github.kobaaiapps.waai.core.Slash.saveUse(use));
        eq(3, back.size(), "覚えた物を読み戻す");
        eq(2L, back.get("grilling")[0], "回数");
        eq(1L, back.get("anthropic-skills:docx")[0], "名前の : は時刻の区切りと取り違えない");
        eq(0, io.github.kobaaiapps.waai.core.Slash.loadUse("bad;a b:1:2;x:-1:2;;:1:2;y:1").size(), "崩れた字は飛ばす");
        java.util.Map<String, long[]> many = new java.util.LinkedHashMap<>();
        for (int i = 0; i < io.github.kobaaiapps.waai.core.Slash.USE_KEEP + 5; i++) io.github.kobaaiapps.waai.core.Slash.used(many, "s" + i, now + i);
        eq(io.github.kobaaiapps.waai.core.Slash.USE_KEEP, many.size(), "覚えるのは USE_KEEP まで");
        ok(!many.containsKey("s0") && many.containsKey("s" + (io.github.kobaaiapps.waai.core.Slash.USE_KEEP + 4)), "古い方から捨てる");
        // Out: サーバーが slash を言う時だけ送る（打てるサーバーだけ）
        final boolean[] sl = {false}, say = {true};
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return true;
            }

            public boolean convSay() {
                return say[0];
            }

            public boolean slash() {
                return sl[0];
            }
        };
        Out o = new Out(new FakeTcp(), wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        o.setRoute(Out.Route.WIFI);
        ok(!o.canSlash(), "古い受け口（slash を言わない）＝出さない");
        eq(Out.Res.DOWN, o.conv("slash " + lid + " -"), "古い受け口へは送らない（知らない命令で切られる）");
        sl[0] = true;
        ok(o.canSlash(), "slash を言う受け口");
        eq(Out.Res.OK, o.conv("slash " + lid + " -"), "送る");
        say[0] = false;
        ok(!o.canSlash(), "打てない受け口（Linux の会話の板だけ）＝出さない");
        eq(Out.Res.DOWN, o.conv("slash " + lid + " -"), "打てない受け口へは送らない");
        eq("[slash " + lid + " -]", wifi.sent.toString(), "送ったのは 1 回だけ");
    }

    /** 会話のパネルのモデル・エフォート（cm・cmset・cmsaid）と使用量（usage）の行・名前・Out の gate。 */
    static void v159() {
        String lid = "local_0000000a-0000-4000-8000-00000000000a";
        io.github.kobaaiapps.waai.core.Model.Cur c = io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " claude-opus-5-5 medium");
        eq("claude-opus-5-5/medium", c.model + "/" + c.effort, "cm の行");
        eq("Opus 5.5・中", io.github.kobaaiapps.waai.core.Model.chip(c), "頭の札（1.89.58: 呼び名「エフォート」は付けない）");
        c = io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " - high");
        eq("?・高", io.github.kobaaiapps.waai.core.Model.chip(c), "モデルが分からない");
        eq("Opus 5", io.github.kobaaiapps.waai.core.Model.chip(io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " claude-opus-5[1m] -")),
                "エフォートの無い札（既定）はモデルだけ（査読 軽微7: 「?」は失敗に見える）");
        eq("既定", io.github.kobaaiapps.waai.core.Model.effortNow(null), "板の今のエフォート");
        eq(null, io.github.kobaaiapps.waai.core.Model.chip(io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " - -")), "どちらも分からなければ札を出さない");
        for (String bad : new String[]{"cm " + lid + " opus", "cm x opus high", "cm " + lid + " Opus high", "cm " + lid + " op;us high",
                "cmx " + lid + " opus high", null}) {
            eq(null, io.github.kobaaiapps.waai.core.Model.cm(bad), "形の違う cm: " + bad);
        }
        eq("Fable 5.2", io.github.kobaaiapps.waai.core.Model.modelName("claude-fable-5-2[1m]"), "1M の印つき");
        eq("Sonnet", io.github.kobaaiapps.waai.core.Model.modelName("sonnet"), "別名");
        eq("Haiku 4.5", io.github.kobaaiapps.waai.core.Model.modelName("claude-haiku-4-5-20251001"), "日付つき");
        eq("Opus 5", io.github.kobaaiapps.waai.core.Model.modelName("claude-opus-5"), "小さい番号なし");
        eq("gpt-x", io.github.kobaaiapps.waai.core.Model.modelName("gpt-x"), "知らない名前はそのまま");
        eq(3, io.github.kobaaiapps.waai.core.Model.family("claude-fable-5-2"), "Fable の番号");
        eq(-1, io.github.kobaaiapps.waai.core.Model.family("claude-opusx-1"), "似た名前は外れ");
        eq("最大", io.github.kobaaiapps.waai.core.Model.effortName("max"), "最大");
        // Codex の会話のカード（記録の turn_context の値・読むだけ）
        eq("gpt-6-luna・中", io.github.kobaaiapps.waai.core.Model.codexChip(io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " gpt-6-luna medium")), "Codex の札");
        eq("gpt-6-luna", io.github.kobaaiapps.waai.core.Model.codexChip(io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " gpt-6-luna -")), "強さが無い");
        eq("Codex", io.github.kobaaiapps.waai.core.Model.codexChip(io.github.kobaaiapps.waai.core.Model.cm("cm " + lid + " - -")), "まだ分からない＝Codex（「モデル」と出さない）");
        eq("Codex", io.github.kobaaiapps.waai.core.Model.codexChip(null), "cm がまだ来ない");
        eq("なし", io.github.kobaaiapps.waai.core.Model.effortName("none"), "Codex の強さ none");
        eq("最小", io.github.kobaaiapps.waai.core.Model.effortName("minimal"), "Codex の強さ minimal");
        eq("cmset " + lid + " fable -", io.github.kobaaiapps.waai.core.Model.set(lid, 3, -1), "モデルだけ");
        eq("cmset " + lid + " - xhigh", io.github.kobaaiapps.waai.core.Model.set(lid, -1, 3), "エフォートだけ");
        eq(null, io.github.kobaaiapps.waai.core.Model.set(lid, -1, -1), "どちらも替えないなら送らない");
        eq(null, io.github.kobaaiapps.waai.core.Model.set(lid, 4, 0), "番号の外");
        eq(null, io.github.kobaaiapps.waai.core.Model.set("local_x", 0, 0), "会話の番号の形");
        eq("[" + lid + ", ok]", java.util.Arrays.toString(io.github.kobaaiapps.waai.core.Model.cmsaid("cmsaid " + lid + " ok")), "cmsaid");
        eq(null, io.github.kobaaiapps.waai.core.Model.cmsaid("cmsaid " + lid + " OK!"), "語の形");
        ok(io.github.kobaaiapps.waai.core.Model.saidNote("running").contains("考え中"), "考え中の訳");
        // 使用量
        java.util.TimeZone jst = java.util.TimeZone.getTimeZone("Asia/Tokyo");
        long now = 1794700800000L;
        io.github.kobaaiapps.waai.core.Model.Usage u = io.github.kobaaiapps.waai.core.Model.usage("usage " + (now - 12 * 60000) + " p "
                + b64u("Weekly · all models") + ",89,1794913199800 " + b64u("Weekly · Fable") + ",61.5,- " + b64u("5-hour limit") + ",7," + (now + 257 * 60000));
        eq(3, u.wins.size(), "枠の数");
        eq("[週 89%（11/17(火) 19:59 に戻る）, 週 Fable 61.5%, 5時間 7%（4時間17分後に戻る）]",
                io.github.kobaaiapps.waai.core.Model.lines(u, now, jst).toString(), "板の行");
        eq("12 分前に読んだ・" + (io.github.kobaaiapps.waai.core.Defaults.PUBLIC ? io.github.kobaaiapps.waai.core.Msg.t("usage.src_p") : io.github.kobaaiapps.waai.core.Defaults.USAGE_SRC_P),
                io.github.kobaaiapps.waai.core.Model.ageWord(u, now), "読んだ時刻と元");
        io.github.kobaaiapps.waai.core.Model.Usage none = io.github.kobaaiapps.waai.core.Model.usage("usage -");
        eq(0L, none.at, "usage - は読めていない");
        long codexAt = now - 2 * 3600000L;
        io.github.kobaaiapps.waai.core.Model.Usage split = io.github.kobaaiapps.waai.core.Model.usage("usage2 - "
                + codexAt + ":l:" + b64u("Codex・週") + ",0,- "
                + (now - 60000) + ":l:" + b64u("Gemini 枠切れ") + ",100," + (now + 60000));
        eq(0L, io.github.kobaaiapps.waai.core.Model.usageGroup(split, 0).at, "Claude の記録がなくても読める");
        io.github.kobaaiapps.waai.core.Model.Usage codexGroup = io.github.kobaaiapps.waai.core.Model.usageGroup(split, 1);
        eq(codexAt, codexGroup.at, "Codex 固有の取得時刻");
        ok(io.github.kobaaiapps.waai.core.Model.usageTime(codexGroup, 1, now, jst).contains("古い記録"), "古さを表示");
        eq("[週 0%]", io.github.kobaaiapps.waai.core.Model.usageLines(codexGroup, 1, now, jst).toString(), "記録された 0%");
        eq("[利用枠を使い切りました（1分後に戻る）]", io.github.kobaaiapps.waai.core.Model.usageLines(
                io.github.kobaaiapps.waai.core.Model.usageGroup(split, 2), 2, now, jst).toString(), "Gemini は枠切れを表示");
        io.github.kobaaiapps.waai.core.Model.Usage gmTok = io.github.kobaaiapps.waai.core.Model.usage("usage2 - - "
                + (now - 60000) + ":l:" + b64u("Gemini 枠切れ") + ",100," + (now - 1000) + ":"
                + b64u("5時間 目安") + ",25.6,-:"
                + b64u("7日間 目安") + ",4.6,-");
        eq("[5時間 目安 25.6%, 7日間 目安 4.6%]", io.github.kobaaiapps.waai.core.Model.usageLines(
                io.github.kobaaiapps.waai.core.Model.usageGroup(gmTok, 2), 2, now, jst).toString(), "Gemini 目安%行を表示し期限切れ枠切れは省く");
        // agy の枠（戻る時刻が先にある割合のある枠）は「使い切りました」でなく Claude と同じ「名前 N%（戻る時刻）」
        io.github.kobaaiapps.waai.core.Model.Usage agyWins = io.github.kobaaiapps.waai.core.Model.usage("usage2 - - "
                + (now - 1000) + ":l:" + b64u("Gemini 5時間") + ",14," + (now + 3600000) + ":"
                + b64u("Gemini 週") + ",70,-:" + b64u("Claude/GPT 5時間") + ",0,-");
        eq("[Gemini 5時間 14%（1時間0分後に戻る）, Gemini 週 70%, Claude/GPT 5時間 0%]", io.github.kobaaiapps.waai.core.Model.usageLines(
                io.github.kobaaiapps.waai.core.Model.usageGroup(agyWins, 2), 2, now, jst).toString(), "agy の枠は使い切りと読み違えない");
        eq(null, io.github.kobaaiapps.waai.core.Model.usage("usage2 - -"), "3 サービス未満は拒否");
        io.github.kobaaiapps.waai.core.Model.UsageCache cache = new io.github.kobaaiapps.waai.core.Model.UsageCache();
        cache.requested("pc-a", 0, 1, 2, 10000L);
        ok(cache.accept("pc-a", 0, 1, 2, split), "今の PC と接続から届いた使用量を受ける");
        eq(split, cache.get("pc-a", 0, 1, 2), "今の接続の使用量を表示");
        ok(!cache.shouldAsk("pc-a", 0, 1, 2, 11000L, 3000L), "同じ接続の連続問い合わせは抑える");
        eq(null, cache.get("pc-b", 1, 1, 2), "別の PC の画面へ前の値を渡さない");
        eq(null, cache.get("pc-a", 0, 0, 2), "別の道へ前の値を渡さない");
        eq(null, cache.get("pc-a", 0, 1, 3), "つなぎ直しに前の値を渡さない");
        cache.clear();
        ok(cache.shouldAsk("pc-a", 0, 1, 2, 11000L, 3000L), "切替で待ち時間を戻す");
        cache.requested("pc-a", 2, 1, 3, 11000L);
        ok(!cache.accept("pc-b", 2, 1, 3, split), "別の PC の応答を捨てる");
        ok(!cache.accept("pc-a", 0, 1, 3, split), "元の PC に戻っても前の世代の応答を捨てる");
        ok(!cache.accept("pc-a", 2, 1, 2, split), "同じ PC の前の接続の応答を捨てる");
        ok(cache.accept("pc-a", 2, 1, 3, split), "問い合わせた新しい接続だけ受ける");
        eq(null, io.github.kobaaiapps.waai.core.Model.ageWord(none, now), "読めていなければ時刻を出さない");
        eq("戻った", io.github.kobaaiapps.waai.core.Model.resetWord(now - 1, now, jst), "過ぎた");
        for (String bad : new String[]{"usage 1 x " + b64u("a") + ",1,-", "usage 1 p", "usage 1 p " + b64u("a") + ",1",
                "usage 1 p " + b64u("a") + ",x,-", "usage 1 p .,1,-", "usage a p " + b64u("a") + ",1,-"}) {
            eq(null, io.github.kobaaiapps.waai.core.Model.usage(bad), "形の違う usage: " + bad);
        }
        // Out: model は打てるサーバーだけ・usage は usage を言うサーバーだけ（古いサーバーは知らない命令で切る＝送らない）
        final boolean[] md = {false}, us = {false}, us2 = {false}, say = {true};
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return true;
            }

            public boolean convSay() {
                return say[0];
            }

            public boolean model() {
                return md[0];
            }

            public boolean usage() {
                return us[0];
            }

            public boolean usage2() {
                return us2[0];
            }
        };
        Out o = new Out(new FakeTcp(), wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        o.setRoute(Out.Route.WIFI);
        String set = io.github.kobaaiapps.waai.core.Model.set(lid, 0, 2);
        ok(!o.canModel() && !o.canUsage(), "古い受け口＝出さない");
        eq(Out.Res.DOWN, o.conv(set), "古い受け口へは cmset を送らない");
        eq(Out.Res.DOWN, o.conv("usage"), "古い受け口へは usage を送らない");
        eq(Out.Res.DOWN, o.askUsage(), "使用量未対応なら問い合わせない");
        md[0] = us[0] = true;
        ok(o.canModel() && o.canUsage(), "言う受け口");
        eq(Out.Res.OK, o.conv(set), "cmset を送る");
        eq(Out.Res.OK, o.conv("usage"), "usage を送る");
        eq(Out.Res.DOWN, o.conv("usage x"), "形の違う usage は送らない");
        say[0] = false;
        ok(!o.canModel() && o.canUsage(), "打てない受け口（Linux）＝替えられない・使用量は見られる");
        eq(Out.Res.DOWN, o.conv(set), "打てない受け口へは cmset を送らない");
        eq("[" + set + ", usage]", wifi.sent.toString(), "送ったのは 2 行");
        eq(Out.Res.OK, o.askUsage(), "旧使用量へ切り替える");
        us2[0] = true;
        eq(Out.Res.OK, o.askUsage(), "新形式を先に使う");
        eq("[" + set + ", usage, usage, usage2]", wifi.sent.toString(), "受け口の対応に合わせる");
        v167();
    }

    /** sessions は許す並び＝4 は native を言うサーバーだけ・2・3 は今まで通り・知らない数は送らない。 */
    static void v167() {
        final boolean[] nat = {false}, ag = {false}, af = {false}, ns = {false}, cn = {false};
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return true;
            }

            public boolean agents() {
                return ag[0];
            }

            public boolean afiles() {
                return af[0];
            }

            public boolean nativeConv() {
                return nat[0];
            }

            public boolean nativeSay() {
                return ns[0];
            }

            public boolean nativeNote() {
                return cn[0];
            }

            public boolean convSay() {   // 打てるサーバー（打てない Linux のサーバーは 5 にしない）
                return true;
            }
        };
        Out o = new Out(new FakeTcp(), wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        o.setRoute(Out.Route.WIFI);
        ok(!o.canNative(), "古い受け口＝native でない");
        eq(Out.Res.DOWN, o.conv("sessions 4"), "native を言わない受け口へは sessions 4 を送らない（古い受け口は断って切る）");
        eq(Out.Res.DOWN, o.conv("sessions 2"), "agents を言わない受け口へは 2 を送らない");
        eq(Out.Res.DOWN, o.conv("sessions 3"), "afiles を言わない受け口へは 3 を送らない");
        eq(Out.Res.DOWN, o.conv("sessions 5"), "知らない数は送らない");
        eq(Out.Res.DOWN, o.conv("sessions x"), "形の違う sessions は送らない");
        eq(Out.Res.OK, o.conv("sessions 1"), "1 はいつも");
        eq(Out.Res.OK, o.conv("sessions 0"), "0 はいつも");
        ag[0] = true;
        eq(Out.Res.OK, o.conv("sessions 2"), "2 は agents の受け口");
        af[0] = true;
        eq(Out.Res.OK, o.conv("sessions 3"), "3 は afiles の受け口");
        nat[0] = true;
        ok(o.canNative(), "native の受け口");
        eq(Out.Res.OK, o.conv("sessions 4"), "4 を送る");
        eq("[sessions 1, sessions 0, sessions 2, sessions 3, sessions 4]", wifi.sent.toString(), "送った行");
        ok(!o.canNativeSay(), "1.68: nsay を言わない受け口");
        eq(Out.Res.DOWN, o.conv("sessions 5"), "1.68: nsay を言わない受け口へは 5 を送らない");
        ns[0] = true;
        ok(o.canNativeSay(), "1.68: nsay の受け口");
        eq(Out.Res.OK, o.conv("sessions 5"), "1.68: 5 を送る");
        ok(!o.canNativeNote(), "1.68.1: cxnote を言わない受け口");
        eq(Out.Res.DOWN, o.conv("sessions 6"), "1.68.1: cxnote を言わない受け口へは 6 を送らない（1.68 の受け口は断って切る）");
        cn[0] = true;
        ok(o.canNativeNote(), "1.68.1: cxnote の受け口");
        eq(Out.Res.OK, o.conv("sessions 6"), "1.68.1: 6 を送る");
        nat[0] = false;
        ok(!o.canNativeSay(), "1.68: native を言わない受け口は 5 にしない");
        ok(!o.canNativeNote(), "1.68.1: native を言わない受け口は 6 にしない");
        eq(Out.Res.DOWN, o.conv("sessions 6"), "1.68.1: native を言わない受け口へは 6 を送らない");
        v172();
    }

    /** sessions 8 は clilive と cliagy を言うサーバーだけ（以前のサーバーは 8 を断って切る）。 */
    static void v172() {
        final boolean[] cl = {false}, agy = {false}, auth = {false};
        FakeTcp wifi = new FakeTcp() {
            public boolean cliAuth() {
                return auth[0];
            }

            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return true;
            }

            public boolean convSay() {
                return true;
            }

            public boolean cliLive() {
                return cl[0];
            }

            public boolean cliAgy() {
                return agy[0];
            }
        };
        Out o = new Out(new FakeTcp(), wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        o.setRoute(Out.Route.WIFI);
        agy[0] = true;
        eq(Out.Res.DOWN, o.conv("sessions 8"), "1.72: clilive を言わない受け口へは 8 を送らない");
        ok(!o.canCliAgy(), "1.72: clilive が無ければ gcli も無い");
        cl[0] = true;
        agy[0] = false;
        ok(o.canCli() && !o.canCliAgy(), "1.71 の受け口");
        eq(Out.Res.DOWN, o.conv("sessions 8"), "1.72: cliagy を言わない受け口へは 8 を送らない");
        eq(Out.Res.OK, o.conv("sessions 7"), "1.71 の受け口へは 7");
        agy[0] = true;
        ok(o.canCliAgy(), "1.72 の受け口");
        eq(Out.Res.OK, o.conv("sessions 8"), "1.72: 8 を送る");
        eq(Out.Res.DOWN, o.conv("sessions 9"), "1.74.13: cliauth を言わない受け口（1.72 の受け口）へは 9 を送らない");
        ok(!o.canCliAuth(), "cliauth が無ければ 9 にしない");
        eq(Out.Res.DOWN, o.conv("sessions 10"), "知らない数は送らない");
        auth[0] = true;
        ok(o.canCliAuth(), "1.74.13: cliauth を言う受け口");
        eq(Out.Res.OK, o.conv("sessions 9"), "1.74.13: 9 を送る（ログインしていない CLI を知らせてもらう）");
        agy[0] = false;
        ok(!o.canCliAuth(), "cliagy が無ければ cliauth も使わない");
        eq(Out.Res.DOWN, o.conv("sessions 9"), "cliagy を言わない受け口へは 9 を送らない");
    }

    /** 以前の実機で見つけた: caps は単語の並び＝頭に空白を付けた言葉では一致しない（カードが出なかった）。Link の読みにその形が無いこと。 */
    static void capsWords159(String testdata) throws java.io.IOException {
        java.io.File root = new java.io.File(testdata).getAbsoluteFile().getParentFile().getParentFile();
        String src = new String(java.nio.file.Files.readAllBytes(new java.io.File(root, "android-remote/src/io/github/kobaaiapps/waai/core/Link.java").toPath()),
                java.nio.charset.StandardCharsets.UTF_8);
        ok(!src.matches("(?s).*cp\\.contains\\(\" .*"), "caps の言葉は空白なしで照らす");
        ok(src.contains("cp.contains(\"model\")") && src.contains("cp.contains(\"usage\")"), "model・usage を読む");
        ok(src.contains("cp.contains(\"fg\")"), "1.60: fg を読む");
    }

    // 「/」・📎 は縦に 1 列・出ていない時は元の余白だけ
    static void v161(String testdata) throws java.io.IOException {
        eq(14, Layout.toolPad(0, 14, 4, 34), "出ていない＝元の余白");
        eq(42, Layout.toolPad(1, 14, 4, 34), "1 つ＝列の幅と空き");
        eq(42, Layout.toolPad(2, 14, 4, 34), "2 つでも 1 列＝同じ余白（前は 72）");
        eq(50, Layout.toolPad(2, 50, 4, 34), "元の余白の方が広ければ元のまま");
        // 上の欄（1 段の帯・高さ 52・幅 265）: 2 つ＝上に「/」・下に 📎・右の端から 4・間 4・上下 2
        int[][] r = Layout.toolCol(265, 52, new boolean[]{true, true}, 34, 4, 2, 2, 4, 40, 20);
        eq("227,2,34,22", joinAll(r[0]), "「/」");
        eq("227,28,34,22", joinAll(r[1]), "📎");
        ok(r[0][1] + r[0][3] + 4 <= r[1][1], "重ならない・間を空ける");
        ok(r[1][1] + r[1][3] <= 52 && r[0][1] >= 0, "欄の中");
        ok(r[0][0] + 34 + 4 == 265, "右の端から side");
        // 2 段の帯（真下が ⏎・Ctrl⏎）は下の空き 6＝段の間 6 と合わせて 12（以前と同じ）
        r = Layout.toolCol(214, 52, new boolean[]{true, true}, 34, 4, 2, 6, 4, 40, 20);
        eq("176,2,34,20", joinAll(r[0]), "2 段の帯の「/」");
        eq("176,26,34,20", joinAll(r[1]), "2 段の帯の 📎");
        ok(52 - (r[1][1] + r[1][3]) >= 6, "下の釦の下の端から欄の下の端まで 6 以上");
        // 低い欄（並べ替えの下限 44・それより低いマス目）でも 20 より小さくしない
        r = Layout.toolCol(160, 44, new boolean[]{true, true}, 34, 4, 2, 2, 4, 40, 20);
        eq(20, r[0][3], "高さ 44 でも 20");
        ok(r[0][1] + 24 == r[1][1], "間 4");
        r = Layout.toolCol(160, 30, new boolean[]{true, true}, 34, 4, 2, 2, 4, 40, 20);
        eq(20, r[1][3], "高さ 30 でも 20（列は上下へはみ出す）");
        // 片方だけ＝高さ maxH まで・縦の真ん中
        r = Layout.toolCol(265, 52, new boolean[]{false, true}, 34, 4, 2, 2, 4, 40, 20);
        eq(null, r[0], "出ていない釦は置かない");
        eq("227,6,34,40", joinAll(r[1]), "1 つ＝40・真ん中");
        r = Layout.toolCol(265, 52, new boolean[]{false, false}, 34, 4, 2, 2, 4, 40, 20);
        ok(r[0] == null && r[1] == null, "どちらも出ていない");
        // 高い欄: maxH で止める
        r = Layout.toolCol(300, 200, new boolean[]{true, true}, 34, 4, 2, 2, 4, 40, 20);
        eq(40, r[0][3], "高い欄でも 40 まで");
        eq(r[0][1] + 44, r[1][1], "間 4");
        // 出し入れ（showIf）の直後に余白（toolPads）・上のバーは 2 段の時に下を空ける
        java.io.File root = new java.io.File(testdata).getAbsoluteFile().getParentFile().getParentFile();
        String src = new String(java.nio.file.Files.readAllBytes(new java.io.File(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteActivity.java").toPath()),
                java.nio.charset.StandardCharsets.UTF_8);
        ok(src.contains("showIf(wbClipBtn, clip);\n        toolPads((avail ? 1 : 0) + (clip ? 1 : 0));"), "釦の出し入れの直後に余白");
        ok(src.contains("dp(two ? 6 : 2)"), "2 段の帯は下を空ける");
        ok(!src.contains("TOOLS_PAD_DP"), "いつも 72dp を取る形は残っていない");
        ok(src.contains("wbField.setMinimumHeight(") && !src.contains("wbField.setMinHeight("), "書く板の欄の下限は View の方（3 行の下限を消さない）");
    }

    static String joinAll(int[] a) {
        StringBuilder b = new StringBuilder();
        for (int v : a) b.append(b.length() == 0 ? "" : ",").append(v);
        return b.toString();
    }

    /** PC の前のウィンドウが Claude のアプリか（fg の行・caps fg の時だけ）・会話の無い「/」の一覧（slash -）・Out の gate。 */
    static void v160() throws Exception {
        eq(1, Link.fgLine("fg 1"), "fg 1");
        eq(0, Link.fgLine("fg 0"), "fg 0");
        for (String bad : new String[]{"fg", "fg 2", "fg 1 x", "fgx 1", null}) eq(-1, Link.fgLine(bad), "形の違う fg: " + bad);
        // Link: caps に fg を言った接続の fg の行だけ使う（caps は単語の並び＝fgx では読まない）
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 3);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void fg(boolean on) {
                synchronized (got) {
                    got.add("fg/" + on);
                }
            }

            public void fgNo() {
                synchronized (got) {
                    got.add("fgno");
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf choices fgx", "fg 1"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(100);
        ok(!link.fgOk() && !link.claudeFront(), "fgx は fg でない（caps は単語の並び）");
        synchronized (got) {
            eq("[]", got.toString(), "caps に fg の無い接続の fg の行は使わない");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf choices fg", "fg 1", "fg 0", "fg 2", "fgno x", "fgno", "fg 1"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 4) break;
            }
            Thread.sleep(10);
        }
        synchronized (got) {
            eq("[fg/true, fg/false, fgno, fg/true]", got.toString(), "fg・fgno の行を受け手へ（形の違う行は読み飛ばす）");
        }
        ok(link.fgOk() && link.claudeFront(), "最後の fg の行");
        link.stop();
        // Out: 前のウィンドウが Claude か（今の道のサーバーの物・Bluetooth の道・並べ替えの間は偽）
        final boolean[] front = {true};
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return true;
            }

            public boolean convSay() {
                return true;
            }

            public boolean slash() {
                return true;
            }

            public boolean claudeFront() {
                return front[0];
            }
        };
        Out o = new Out(new FakeTcp(), wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        ok(!o.claudeFront(), "道が決まっていない");
        o.setRoute(Out.Route.WIFI);
        ok(o.claudeFront(), "網の道の受け口が Claude と言う");
        front[0] = false;
        ok(!o.claudeFront(), "Claude でない");
        front[0] = true;
        o.setEditing(true);
        ok(!o.claudeFront(), "並べ替えの間");
        o.setEditing(false);
        // Claude の時だけ打つ字（text … c）
        eq(Out.Res.OK, o.textClaude("/handoff "), "Claude と言う受け口へは c を付けて送る");
        eq(Proto.text("/handoff ") + " c", wifi.sent.get(wifi.sent.size() - 1), "text <b64> c");
        front[0] = false;
        eq(Out.Res.DOWN, o.textClaude("/x "), "Claude と言っていない時は送らない");
        front[0] = true;
        o.setRoute(Out.Route.BT);
        ok(!o.claudeFront(), "Bluetooth の道");
        ok(o.textClaude("/x ") != Out.Res.OK, "Bluetooth の道では送らない");
        o.setRoute(Out.Route.USB);
        ok(!o.claudeFront(), "USB の受け口は言っていない（古い受け口）");
        ok(o.textClaude("/x ") != Out.Res.OK, "c を知らない受け口へは送らない");
        // 会話の無い「/」の一覧（slash -）
        eq("slash - -", io.github.kobaaiapps.waai.core.Slash.ask("-", null), "会話の無い一覧を聞く");
        eq("slash - 0123456789", io.github.kobaaiapps.waai.core.Slash.ask(io.github.kobaaiapps.waai.core.Slash.HOME, "0123456789"), "前に受けた印");
        eq(null, io.github.kobaaiapps.waai.core.Slash.ask("--", null), "形の違う番号");
        io.github.kobaaiapps.waai.core.Slash.Got g = io.github.kobaaiapps.waai.core.Slash.parse("slash - 0123456789 handoff," + b64u("引き継ぐ。") + ",.,u context,.,.,b");
        ok(g != null && "-".equals(g.lid) && g.items.size() == 2, "会話の無い一覧を読む");
        io.github.kobaaiapps.waai.core.Slash.Got none = io.github.kobaaiapps.waai.core.Slash.parse("slash - - -");
        ok(none != null && none.items.isEmpty(), "出さない受け口");
        eq(null, io.github.kobaaiapps.waai.core.Slash.parse("slash -- 0123456789 ="), "形の違う番号は捨てる");
        o.setRoute(Out.Route.WIFI);
        eq(Out.Res.OK, o.conv("slash - -"), "Out の gate は slash - を通す");
        eq("slash - -", wifi.sent.get(wifi.sent.size() - 1), "送った（道を替えた時の release の後）");
    }

    static String names(java.util.List<io.github.kobaaiapps.waai.core.Slash.Item> l) {
        java.util.List<String> o = new java.util.ArrayList<>();
        for (io.github.kobaaiapps.waai.core.Slash.Item it : l) o.add(it.name);
        return o.toString();
    }

    static void convRoute151() {
        final long[] now = {0};
        final boolean[] usbConv = {false}, wifiConv = {true}, wifiCaps = {false};   // wifiCaps: 網のサーバーの caps（choices）が来たか（最初は来ていない）
        FakeTcp usb = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean conv() {
                return usbConv[0];
            }
        };
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() {
                return wifiCaps[0];
            }

            public boolean conv() {
                return wifiConv[0];
            }

            public boolean convSay() {
                return true;
            }

            public boolean replies() {
                return true;
            }
        };
        FakeBt b = new FakeBt();
        Out o = new Out(usb, wifi, b, run128(), clock128(now));
        eq(true, o.convWhy() != null && o.convWhy().contains("決まっていない"), "道が無い");
        eq(true, o.convPending(), "1.89.2: 道が決まっていない＝つないでいる途中（呼ぶ側が 60 秒で打ち切る）");
        o.setRoute(Out.Route.BT);
        eq(true, o.convWhy().contains("Bluetooth"), "打つ道が Bluetooth＝会話の板は出ない（訳を言う）");
        eq(false, o.canConv(), "Bluetooth の道では出さない");
        eq(false, o.convPending(), "1.89.2: Bluetooth の道＝途中ではない（待たずに出せない道として扱う）");
        o.setRoute(Out.Route.WIFI);
        eq(true, o.convPending(), "1.89.2: 網の道は上がったが caps（choices）がまだ＝つないでいる途中");
        eq(true, o.convWhy().contains("返事待ち"), "1.89.2: caps 待ちの訳");
        wifiCaps[0] = true;
        eq(false, o.convPending(), "1.89.2: 網の道が上がり caps（choices）が来ている＝途中ではない");
        eq(null, o.convWhy(), "網の道の受け口が会話の板を言う");
        eq(Out.Res.OK, o.conv("watch local_0000000a-0000-4000-8000-00000000000a"), "網の道へ送る");
        eq("[watch local_0000000a-0000-4000-8000-00000000000a]", wifi.sent.toString(), "網の道の受け口へ");
        wifiConv[0] = false;
        eq(true, o.convWhy().contains("チャット画面がオフ"), "受け口が会話の板を言わない");
        wifi.up = false;
        eq(true, o.convWhy().contains("上がっていない"), "網の道が下りている");
        eq(true, o.convPending(), "1.89.2: 網の道が上がっていない＝つないでいる途中");
        wifi.up = true;
        eq(false, o.convPending(), "1.89.2: 網の道が上がれば途中ではない");
        wifi.up = false;
        o.setRoute(Out.Route.USB);
        eq(true, o.convWhy().contains("チャット画面がオフ"), "USB の受け口も言わない");
        usbConv[0] = true;
        eq(null, o.convWhy(), "USB で出せる");
    }

    /** 話し言葉・鍵盤の改行は key nl（サーバーが caps nl を言う時だけ・Bluetooth と古いサーバーは Enter）。 */
    static void newline129() {
        final long[] now = {0};
        FakeTcp usb = new FakeTcp() {
            public boolean nlOk() {
                return true;
            }
        };
        FakeTcp wifi = new FakeTcp();   // 古いサーバー（caps に nl が無い）
        FakeBt b = new FakeBt();
        Out o = new Out(usb, wifi, b, run128(), clock128(now));
        o.setRoute(Out.Route.USB);
        eq(Out.Res.OK, o.newline(), "USB で送れる");
        eq("[key nl]", usb.sent.toString(), "受け口が nl を言えば key nl（Claude の窓なら PC が Shift＋Enter）");
        usb.sent.clear();
        o.key("enter");
        eq("[key enter]", usb.sent.toString(), "送る釦は今まで通り key enter");
        o.setRoute(Out.Route.WIFI);
        o.newline();
        eq("[key enter]", wifi.sent.toString(), "古い受け口（nl を知らない＝断って切る）には key enter");
        o.setRoute(Out.Route.BT);
        b.sent.clear();
        eq(Out.Res.OK, o.newline(), "Bluetooth は Enter のキー");
        ok(!b.sent.isEmpty() && !usb.sent.contains("key nl key nl"), "Bluetooth は HID の Enter（nl は送らない）");
    }

    /** Bluetooth が切れて戻った最初の tick で、マウス 0 とキーの報告 0 を送り直す（PC に押したまま・Ctrl を残さない）。 */
    static void btBack128() {
        final long[] now = {0};
        FakeBt b = new FakeBt();
        Out o = new Out(new FakeTcp(), new FakeTcp(), b, run128(), clock128(now));
        o.setRoute(Out.Route.BT);
        o.tick();
        b.sent.clear();
        o.tick();
        eq("[]", b.sent.toString(), "初めからつながっていれば何も送らない");
        b.up = false;
        o.tick();
        eq("[]", b.sent.toString(), "切れている間は送らない");
        b.up = true;
        o.tick();
        eq("[2:0000000000, 1:0000000000000000]", b.sent.toString(), "切れて戻った最初の tick でマウス 0 とキーの報告 0 を送る");
        ok(!o.dirty(), "通ったら汚れは下りる");
        b.sent.clear();
        o.tick();
        eq("[]", b.sent.toString(), "次の tick からは送らない（報告 2 通だけ）");
        // ほかの道の間に戻った＝Bluetooth に替わった最初の tick で送る
        o.setRoute(Out.Route.USB);
        b.up = false;
        o.tick();
        b.up = true;
        o.tick();
        b.sent.clear();
        o.setRoute(Out.Route.BT);
        o.tick();
        eq("[2:0000000000, 1:0000000000000000]", b.sent.toString(), "ほかの道の間に戻った時は Bluetooth に替わった最初の tick で送る");
        // 起動した時にまだつながっていない→初めてつながった＝切れて戻ったではない（離し直さない）
        FakeBt b2 = new FakeBt();
        b2.up = false;
        Out o2 = new Out(new FakeTcp(), new FakeTcp(), b2, run128(), clock128(now));
        o2.setRoute(Out.Route.BT);
        o2.tick();
        b2.up = true;
        b2.sent.clear();
        o2.tick();
        eq("[]", b2.sent.toString(), "起動の後の初めのつながりでは離す報告を送らない");
    }

    /** PC が通知（CCCD）を入れていない報告は、汚れの送り直しで断られた数を増やさず、汚れも下りる。 */
    static void muted128() {
        final long[] now = {0};
        FakeBt b = new FakeBt() {
            public boolean report(int id, byte[] data) {
                if (id != Hid.KEYBOARD) return super.report(id, data);
                calls++;
                sent.add(id + ":" + hex(data) + "!");
                return false;   // Windows がキーボードの通知を入れていない（BtHid.report は許しが無いと必ず false）
            }

            public boolean muted(int id) {
                return id == Hid.KEYBOARD;
            }
        };
        Out o = new Out(new FakeTcp(), new FakeTcp(), b, run128(), clock128(now));
        o.setRoute(Out.Route.BT);
        o.tick();
        now[0] += Out.MUTE_GRACE_MS;   // 初めのつながりからも MUTE_GRACE_MS は待つ＝過ぎてから
        o.tick();
        o.releaseAll();   // キーボードの離すが 3 回断られて汚れ
        ok(o.dirty(), "キーボードの離すが通らず汚れ");
        long f0 = o.stats()[1];
        for (int i = 0; i < 10; i++) {
            now[0] += 250;
            o.tick();
        }
        eq(f0, o.stats()[1], "通知の無い報告は送り直しで断られた数を増やさない");
        ok(!o.dirty(), "通知の無い報告は通った扱い＝汚れが下りる");
        // 戻った直後（MUTE_GRACE_MS の間）は Windows が後から通知を入れるのを待つ（送らず・数えず・汚れは残す）
        b.up = false;
        o.tick();
        b.up = true;
        b.sent.clear();
        o.tick();
        ok(o.dirty(), "戻った直後は汚れを残す（キーボードの通知を待つ）");
        eq("[2:0000000000]", b.sent.toString(), "通知の無いキーボードへは送らない");
        eq(f0, o.stats()[1], "待つ間も断られた数は増えない");
        now[0] += Out.MUTE_GRACE_MS;
        o.tick();
        ok(!o.dirty(), "MUTE_GRACE_MS 過ぎたら通った扱い");
        // 許しのある報告が断られた（溢れ）時は今まで通り、通るまで送り直して数える
        FakeBt full = new FakeBt() {
            public boolean report(int id, byte[] data) {
                if (id != Hid.KEYBOARD) return super.report(id, data);
                calls++;
                return false;
            }
        };
        Out o2 = new Out(new FakeTcp(), new FakeTcp(), full, run128(), clock128(now));
        o2.setRoute(Out.Route.BT);
        o2.tick();
        o2.releaseAll();
        long g0 = o2.stats()[1];
        o2.tick();
        ok(o2.dirty() && o2.stats()[1] > g0, "許しのある報告が断られたら今まで通り送り直して数える");
    }

    /** 上の道の試しの間（RemoteService から Router へ移した）を時刻の表で。 */
    static void probe128() {
        long t = 1000000;
        Router r = new Router();
        ok(r.probeDue(t), "始めはすぐ試す");
        r.probed(t, true);
        ok(!r.probeDue(t + Router.PROBE_MS), "15 秒は試さない");
        ok(r.probeDue(t + Router.PROBE_MS + 1), "15 秒過ぎたら試す");
        r.moved(t + 1000, Out.Route.BT, Out.Route.USB);   // 試しで USB へ上がった
        r.moved(t + 4000, Out.Route.USB, Out.Route.BT);   // 3 秒で落ちた（届いたが鍵で断られる等）
        eq(30000L, r.probeEvery(), "上がって 3 秒で落ちたら試す間を倍に");
        ok(!r.probeDue(t + 30000), "次の試しは 30 秒後（まだ）");
        ok(r.probeDue(t + 30001), "次の試しは 30 秒後");
        ok(!r.usbFastDue(t + 8000), "すぐ落ちた（戻り）は USB の速い試しにしない");
        r.probed(t + 30001, true);
        r.moved(t + 31000, Out.Route.BT, Out.Route.USB);
        r.steady(t + 31000 + Router.STEADY_MS, true);
        eq(30000L, r.probeEvery(), "60 秒ちょうどではまだ戻さない");
        r.steady(t + 31000 + Router.STEADY_MS + 1, false);
        eq(30000L, r.probeEvery(), "つながっていなければ戻さない");
        r.steady(t + 31000 + Router.STEADY_MS + 1, true);
        eq(Router.PROBE_MS, r.probeEvery(), "上の道で 60 秒続いたら試す間を戻す");
        Router rm = new Router();
        for (int i = 0; i < 10; i++) {
            rm.moved(i * 100000L, Out.Route.WIFI, Out.Route.USB);
            rm.moved(i * 100000L + 3000, Out.Route.USB, Out.Route.WIFI);
        }
        eq(Router.PROBE_MAX_MS, rm.probeEvery(), "倍々は 5 分まで");
        // USB を抜いた（戻りでない）後の 60 秒は USB だけを 3 秒ごとに試す（普段の試しは 15 秒ごとのまま）
        Router ru = new Router();
        long u = 500000;
        ru.probed(u - 1000, true);
        ru.moved(u, Out.Route.USB, Out.Route.WIFI);
        ok(!ru.usbFastDue(u + 2000), "USB の速い試しも前の試しから 3 秒あける");
        ok(ru.usbFastDue(u + 2001), "USB を抜いた後は 3 秒ごとに USB を試す");
        ru.probed(u + 2001, false);
        ok(!ru.probeDue(u + 2001), "速い試しは普段の試しの時刻を動かさない");
        ok(!ru.usbFastDue(u + 5001), "3 秒あける");
        ok(ru.usbFastDue(u + 5002), "また 3 秒後");
        ok(ru.probeDue(u - 1000 + Router.PROBE_MS + 1), "普段の試しは今まで通り 15 秒ごと");
        ok(!ru.usbFastDue(u + Router.USB_FAST_FOR_MS), "60 秒たったら速い試しは終わる");
        ru.reset();
        ok(!ru.usbFastDue(u + 3000) && ru.probeDue(u + 3000) && ru.probeEvery() == Router.PROBE_MS, "相手の PC を替えたら試しの間も戻す");
    }

    /** 網の道は候補を一巡してつなぎ損ねたら WIFI_FAIL_MS で見切る（一巡しなければ今まで通り候補×6 秒）。 */
    static void netRound128() {
        Router r = new Router();
        r.decide(0, Router.Mode.AUTO, st(false, true, true));   // USB
        Router.Status s = st(false, true, true);
        s.netCount = 3;
        eq(Out.Route.WIFI, r.decide(5000, Router.Mode.AUTO, s), "USB → 網の道");
        s.netMisses = 1;
        eq(Out.Route.WIFI, r.decide(6000, Router.Mode.AUTO, s), "1 つ目の候補が断られた");
        s.netMisses = 2;
        eq(Out.Route.WIFI, r.decide(7000, Router.Mode.AUTO, s), "2 つ目の候補が断られた");
        s.netMisses = 3;
        eq(Out.Route.WIFI, r.decide(5000 + Router.WIFI_FAIL_MS - 1, Router.Mode.AUTO, s), "一巡しても WIFI_FAIL_MS までは待つ");
        eq(Out.Route.BT, r.decide(5000 + Router.WIFI_FAIL_MS, Router.Mode.AUTO, s), "候補を一巡してつなぎ損ねたら 6 秒で Bluetooth（前は 3×6 秒）");
        Router r2 = new Router();
        r2.decide(0, Router.Mode.AUTO, st(false, true, true));
        Router.Status s2 = st(false, true, true);
        s2.netCount = 3;
        s2.netMisses = 7;   // 前の網の道の分（数え始めは道を替えた時）
        eq(Out.Route.WIFI, r2.decide(5000, Router.Mode.AUTO, s2), "USB → 網の道（前の分を数えない）");
        s2.netMisses = 9;
        eq(Out.Route.WIFI, r2.decide(5000 + 3 * Router.WIFI_FAIL_MS - 1, Router.Mode.AUTO, s2), "2 つしか断られていなければ一巡まで待つ");
        eq(Out.Route.BT, r2.decide(5000 + 3 * Router.WIFI_FAIL_MS, Router.Mode.AUTO, s2), "3×6 秒で Bluetooth（今まで通り）");
    }

    /** 試しは Python の本物のサーバーに Link と同じ道（TLS → 合言葉の 1 行）で（test.sh がサーバーを立てた時だけ）。 */
    static void reachTls128(int port) {
        ok(Link.reach(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return TEST_PIN;
            }
        }), 1000, 2000), "試し: TLS を握って合言葉まで読めた＝届いた");
        ok(!Link.reach(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return (TEST_PIN.charAt(0) == '0' ? '1' : '0') + TEST_PIN.substring(1);   // 必ず違う値（決まった字の置き換えだと、その字の無い証明書で同じ値のままになる）
            }
        }), 1000, 2000), "試し: 証明書の値が違えば届かない（上がって 5 秒止まらない）");
    }

    static void video123() throws Exception {
        // 行と二進
        byte[] wire = ("nonce ab\r\nvframe x\n" + "\u0000\n\rÿ").getBytes(StandardCharsets.ISO_8859_1);
        byte[] tail = "ok 1\n".getBytes(StandardCharsets.UTF_8);
        byte[] all = new byte[wire.length + tail.length];
        System.arraycopy(wire, 0, all, 0, wire.length);
        System.arraycopy(tail, 0, all, wire.length, tail.length);
        LineIn in = new LineIn(new java.io.ByteArrayInputStream(all));
        eq("nonce ab", in.readLine(), "行（\\r は捨てる）");
        eq("vframe x", in.readLine(), "頭の行");
        byte[] got = in.readBytes(4);
        ok(got[0] == 0 && got[1] == '\n' && got[2] == '\r' && (got[3] & 0xff) == 0xff, "二進は字に直さずそのまま");
        eq("ok 1", in.readLine(), "二進の後の行も読める");
        eq(null, in.readLine(), "切れたら null");
        LineIn cut = new LineIn(new java.io.ByteArrayInputStream(new byte[]{1, 2}));
        try {
            cut.readBytes(3);
            ok(false, "途中で切れたら例外");
        } catch (java.io.IOException e) {
            ok(true, "途中で切れたら例外");
        }
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < 200000; i++) big.append("abcdefgh");
        LineIn bigIn = new LineIn(new java.io.ByteArrayInputStream((big + "\nx\n").getBytes(StandardCharsets.US_ASCII)));
        eq(1600000, bigIn.readLine().length(), "溜め場所より長い行（JPEG の base64）");
        eq("x", bigIn.readLine(), "その次の行");
        // vframe の頭
        String sha = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        Screen.VHead hd = Screen.vhead("vframe 9 1600 1000 1 52314 " + sha);
        ok(hd != null && hd.id == 9 && hd.w == 1600 && hd.h == 1000 && hd.key && hd.len == 52314, "vframe の頭");
        for (String bad : new String[]{"vframe 9 1600 1000 2 5 " + sha, "vframe 9 1600 1000 1 0 " + sha, "vframe 9 8 1000 1 5 " + sha,
                "vframe 9 1600 1000 1 99999999 " + sha, "vframe 9 1600 1000 1 5 " + sha.substring(1), "vframe 9 1600 1000 1 5"}) {
            eq(null, Screen.vhead(bad), "形の違う頭は読めない（切る）: " + bad);
        }
        byte[] data = "abc".getBytes(StandardCharsets.US_ASCII);
        Screen.VHead good = Screen.vhead("vframe 1 16 16 0 3 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        ok(Screen.shaOk(good, data), "sha256 が合う");
        ok(!Screen.shaOk(good, "abd".getBytes(StandardCharsets.US_ASCII)), "中身を差し替えたら合わない");
        // view の5つ目
        eq("view 3 app 80 1600 v", Screen.view(3, "app", 2, "v"), "動画で");
        eq("view 3 app 80 1600 vk", Screen.view(3, "app", 2, "vk"), "鍵の絵をください");
        eq("view 3 app 80 1600", Screen.view(3, "app", 2, null), "受け口が h264 を言わない＝今の形");
        eq("view 3 app 80 1600", Screen.view(3, "app", 2, "zz"), "知らない語は付けない");
        // スマホで画像が占める点の数に合わせて頼む（段の上限まで・64 px 刻みに切り上げ・下は 640）
        eq("view 3 app 82 1472 v", Screen.view(3, "app", 3, "v", 1440), "ZenFone 5 の横の帯の下（1440px）＝1472 で頼む");
        eq("view 3 app 82 2240 v", Screen.view(3, "app", 3, "v", 4000), "拡大して段の上限を超えたら段の上限");
        eq("view 3 app 82 2240 v", Screen.view(3, "app", 3, "v", 0), "知らない時は段の上限");
        // 6つ目 w＝スマホは Wi-Fi にいる（動画の時だけ）
        eq("view 3 app 82 2240 v w", Screen.view(3, "app", 3, "v", 0, true), "Wi-Fi にいる");
        eq("view 3 app 82 2240 vk w", Screen.view(3, "app", 3, "vk", 0, true), "鍵の絵の頼みにも");
        eq("view 3 app 82 2240 v", Screen.view(3, "app", 3, "v", 0, false), "Wi-Fi にいない＝今の形");
        eq("view 3 app 82 2240", Screen.view(3, "app", 3, null, 0, true), "JPEG には付けない（受け口が6つ目だけを断る）");
        // 6つ目は印の並び（w・s・ws）
        eq("view 3 app 82 2240 v s", Screen.view(3, "app", 3, "v", 0, false, true), "仕上げの1枚を受ける");
        eq("view 3 app 82 2240 v ws", Screen.view(3, "app", 3, "v", 0, true, true), "両方");
        eq("view 3 app 82 2240", Screen.view(3, "app", 3, null, 0, true, true), "JPEG には付けない");
        String shaS = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        Screen.VHead sh = Screen.vhead("still 12 2880 1800 0 412345 " + shaS);
        ok(sh != null && sh.still && !sh.key && sh.id == 12 && sh.w == 2880 && sh.h == 1800 && sh.len == 412345, "仕上げの1枚の頭");
        ok(Screen.vhead("vframe 12 2880 1800 1 4123 " + shaS) != null && !Screen.vhead("vframe 12 2880 1800 1 4123 " + shaS).still, "動画は still でない");
        ok(Screen.vhead("stil 12 2880 1800 0 4123 " + shaS) == null, "知らない語は読まない");
        eq(640, Screen.maxLong(3, 100), "小さすぎる時は 640");
        eq(640, Screen.maxLong(1, 300), "段の上限より下でも 640 まで（ふつう＝1280）");
        eq(640, Screen.maxLong(0, 300), "軽い（960）でも下は 640");
        // 最高の段だけ、USB・caps big の時は戻し手が戻せる長い辺まで上げる
        eq(1664, Screen.maxLong(3, 1650, 3840), "拡大していなければ今まで通り電話の点まで");
        eq(3328, Screen.maxLong(3, 3300, 3840), "2 倍に拡大＝原寸の方へ大きく");
        eq(3840, Screen.maxLong(3, 5000, 3840), "戻し手の上限まで");
        eq(2240, Screen.maxLong(3, 5000, 0), "big が無ければ最高は 2240 のまま");
        eq(1600, Screen.maxLong(2, 5000, 3840), "細かいの段は上げない");
        eq(4096, Screen.maxLong(3, 9000, 9999), "受け口の上限（4096）より上は頼まない");
        eq("view 3 app 82 3328 v", Screen.view(3, "app", 3, "v", 3300, false, false, 3840), "view の幅");
        eq("view 3 app 82 2240", Screen.view(3, "app", 3, null, 3300, false, false, 3840), "JPEG では上げない");
        Screen.Fits zf5 = new Screen.Fits() {   // スマホの avc 戻し手（3840×2160・972000 blocks/s）
            public boolean ok(int w, int h) {
                return w <= 3840 && h <= 2160 && ((w + 15) / 16) * ((h + 15) / 16) * 30L <= 972000;
            }
        };
        eq(3840, Screen.bigLong(1664, 936, zf5), "16:9 は 3840×2160 まで");
        eq(0, Screen.bigLong(1990, 2240, zf5), "縦長（DualUp）は縦が 2160 を越える＝上げない");
        eq(0, Screen.bigLong(0, 936, zf5), "大きさを知らない");
        ok(io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf screen h264 net still big " + "0".repeat(64)).contains("big"), "caps の big");
        // 面へ渡してから画面の合成へ渡るまで（番号で突き合わせ・知らない番号と二度目は数えない）
        Screen.ShowLag shl = new Screen.ShowLag();
        eq("", shl.note(), "無ければ空");
        shl.released(10, 1_000_000_000L);
        shl.released(11, 1_033_000_000L);
        shl.released(12, 1_066_000_000L);
        shl.presented(10, 1_002_000_000L, true);
        shl.presented(10, 1_050_000_000L, true);   // 同じ画像の二度目
        shl.presented(11, 1_036_500_000L, true);
        shl.presented(99, 2_000_000_000L, true);   // 知らない番号
        shl.presented(12, 1_070_000_000L, true);
        eq(" show=3.5 show_max=4.0 show_n=3 show_path=gl", shl.note(), "中央・一番大きい・数・面");
        eq("", shl.note(), "読むと数え直す");
        for (int i = 0; i < 70; i++) shl.released(100 + i, 5_000_000_000L + i);
        shl.presented(100, 6_000_000_000L, false);
        eq("", shl.note(), "古い番号（64 より前）は忘れている");
        shl.presented(169, 5_000_000_069L + 8_000_000L, false);
        eq(" show=8.0 show_max=8.0 show_n=1 show_path=tv", shl.note(), "番号で突き合わせ");
        // TextureView はその時までに渡した一番新しい画像で数える（時刻の画像はまだ前の物）
        shl.released(200, 9_000_000_000L);
        shl.released(201, 9_033_000_000L);
        shl.presentedLatest(9_040_000_000L, false);   // 201 から 7ms
        shl.presentedLatest(9_041_000_000L, false);   // 201 はもう数えた・200 は飛ばされた＝数えない
        eq(" show=7.0 show_max=7.0 show_n=1 show_path=tv", shl.note(), "一番新しい絵だけ・飛ばされた古い絵は拾わない");
        shl.released(300, 10_000_000_000L);
        shl.presentedLatest(10_006_000_000L, false);
        shl.presentedLatest(9_999_000_000L, false);   // 渡す前の時刻＝数えない
        eq(" show=6.0 show_max=6.0 show_n=1 show_path=tv", shl.note(), "一番新しい絵から・一度だけ");
        // 使う fit は 2 刻み以上離れて、上げるのは 0.4 秒・下げるのは 3 秒落ち着いてから（64 の境目を行き来しない）
        eq(0, Screen.nextFit(0, 1472, 100), "最初も 0.4 秒は待つ");
        eq(1472, Screen.nextFit(0, 1472, 400), "最初は 0.4 秒で使う");
        eq(1472, Screen.nextFit(1472, 1408, 10000), "1 刻み下（比の丸めの 1px）は替えない");
        eq(1472, Screen.nextFit(1472, 1536, 10000), "1 刻み上も替えない");
        eq(1600, Screen.nextFit(1472, 1600, 400), "2 刻み上（拡大）は 0.4 秒で上げる");
        eq(1600, Screen.nextFit(1600, 1408, 2000), "下げるのは 3 秒待つ");
        eq(1408, Screen.nextFit(1600, 1408, 3000), "3 秒続けば下げる");
        eq(1600, Screen.nextFit(1600, 0, 5000), "知らない時は今のまま");
        // 戻し手の選び（Codec2 の QTI を先に・ハードだけ・.secure は外す）と段ごとの印
        eq("c2.qti.avc.decoder", io.github.kobaaiapps.waai.core.DecPick.pickName(
                new String[]{"OMX.qcom.video.decoder.avc", "c2.qti.avc.decoder", "c2.android.avc.decoder"},
                new boolean[]{true, true, false}), "c2.qti を先に");
        eq("OMX.qcom.video.decoder.avc", io.github.kobaaiapps.waai.core.DecPick.pickName(
                new String[]{"c2.qti.avc.decoder.secure", "OMX.qcom.video.decoder.avc", "c2.android.avc.decoder"},
                new boolean[]{true, true, false}), ".secure は外す・次のハード");
        eq(null, io.github.kobaaiapps.waai.core.DecPick.pickName(new String[]{"c2.android.avc.decoder"}, new boolean[]{false}), "ハードが無ければ既定（null）");
        // Qualcomm は速く回す（operating-rate）と実時間（priority）を同じ段に付けない
        String qc = "OMX.qcom.video.decoder.avc";
        eq("low-latency vdec-lowlatency qti-picture-order qti-low-latency operating-rate=max",
                io.github.kobaaiapps.waai.core.DecPick.describe(0, qc), "QTI の 0 段目");
        eq("low-latency vdec-lowlatency qti-picture-order qti-low-latency operating-rate=120",
                io.github.kobaaiapps.waai.core.DecPick.describe(1, "c2.qti.avc.decoder"), "1 段目は速く回すを 120 に");
        eq("qti-picture-order qti-low-latency", io.github.kobaaiapps.waai.core.DecPick.describe(2, qc), "査読 F1: 2 段目は qti の印だけ（速く回すと離す）");
        eq("operating-rate=max", io.github.kobaaiapps.waai.core.DecPick.describe(3, qc), "3 段目は速く回す（最大）だけ");
        eq("operating-rate=120", io.github.kobaaiapps.waai.core.DecPick.describe(4, qc), "4 段目は速く回す（120）だけ");
        eq("priority", io.github.kobaaiapps.waai.core.DecPick.describe(5, qc), "5 段目は実時間だけ");
        eq("none", io.github.kobaaiapps.waai.core.DecPick.describe(6, qc), "最後の段は何も付けない");
        for (int t = 0; t < io.github.kobaaiapps.waai.core.DecPick.TRIES; t++) {
            ok(!(io.github.kobaaiapps.waai.core.DecPick.rate(t, qc) > 0 && io.github.kobaaiapps.waai.core.DecPick.priority0(t, qc)),
                    "QTI はどの段でも速く回すと実時間を一緒にしない（" + t + "）");
            ok(!(io.github.kobaaiapps.waai.core.DecPick.rate(t, "c2.mtk.avc.decoder") > 0 && io.github.kobaaiapps.waai.core.DecPick.priority0(t, "c2.mtk.avc.decoder")),
                    "ほかの戻し手も一緒にしない（" + t + "）");
        }
        eq("low-latency vdec-lowlatency priority", io.github.kobaaiapps.waai.core.DecPick.describe(0, "c2.mtk.avc.decoder"),
                "QTI でなければ QTI の印は付けない（実時間は付ける）");
        // 溜め場所: JPEG は一番新しい物だけ・動画は順に全部・溜まりすぎたら鍵の画像まで飛ばす
        Screen.FrameQ<K> q = new Screen.FrameQ<>();
        q.put(new K("j1", false, false));
        q.put(new K("j2", false, false));
        eq("j2", drain(q), "JPEG は一番新しい物だけ");
        eq(1, q.drainDropped(), "捨てた数");
        q.put(new K("k1", true, true));
        q.put(new K("p1", true, false));
        q.put(new K("p2", true, false));
        eq("k1 p1 p2", drain(q), "動画は順に全部");
        for (int i = 0; i < Screen.FrameQ.MAX; i++) q.put(new K("p" + i, true, false));
        q.put(new K("px", true, false));
        ok(q.wantKey(), "溜まりすぎ＝鍵の絵を頼む");
        q.put(new K("py", true, false));
        eq("", drain(q), "鍵の絵まで続きの絵は捨てる");
        q.put(new K("k2", true, true));
        q.put(new K("p3", true, false));
        ok(!q.wantKey(), "鍵の絵が来たら頼みは終わり");
        eq("k2 p3", drain(q), "鍵の絵から続ける");
        q.put(new K("p4", true, false));
        q.put(new K("k3", true, true));
        q.needKey();
        eq("k3", drain(q), "戻し手が鍵の絵を待つ＝前の続きの絵は捨て、溜まっている鍵の絵から");
        q.needKey();
        ok(q.wantKey(), "溜まっていなければ鍵の絵を頼む");
        q.put(new K("j3", false, false));
        q.put(new K("p5", true, false));
        eq("j3", drain(q), "JPEG は通る・続きの絵は鍵の絵まで飛ばす");
        // 仕上げの1枚は重ね画像＝並んでいる動画の画像は捨てない（続きが壊れる）・前の JPEG と仕上げだけ捨てる
        Screen.FrameQ<K> sq = new Screen.FrameQ<>();
        sq.put(new K("k70", true, true));
        sq.put(new K("p71", true, false));
        sq.put(K.still("s72"));
        sq.put(K.still("s73"));
        sq.put(new K("p74", true, false));
        eq("k70 p71 s73 p74", drain(sq), "動画の絵は残し、古い仕上げだけ捨てる");
        eq(1, sq.drainDropped(), "捨てたのは仕上げ1枚");
        sq.put(K.still("s80"));
        sq.put(new K("j81", false, false));
        eq("j81", drain(sq), "JPEG は今まで通り全部を置き換える");
        // 仕上げの1枚を開いた数と ms は5秒の記録に（無い時は出さない）
        Screen.Stats st = new Screen.Stats();
        st.recv(0, 1000);
        st.shown(10, 20, 1600, 900);
        ok(!st.line(6000).contains("仕上げ"), "仕上げが無ければ出さない");
        st.recv(0, 1000);
        st.still(40, 300 * 1024, 2);
        st.still(60, 500 * 1024, 2);
        String sl = st.line(6000);
        ok(sl.contains("仕上げ 2 枚（開く 平均 50 ms 最大 60 ms・平均 400 KB・間引き 1/2）"), sl);
        // 捨てた画像の一番大きい番号を受けた扱いにする（PC が待ち続けない）・入れずに捨てた時は false
        Screen.FrameQ<K> g = new Screen.FrameQ<>();
        g.drainGone();
        ok(g.put(new K("k10", true, true)), "鍵の絵は入る");
        for (int i = 11; i < 11 + Screen.FrameQ.MAX; i++) g.put(new K("p" + i, true, false));
        ok(!g.put(new K("p40", true, false)), "溢れた後の続きの絵は入れない＝呼ぶ側がすぐ受けたと言う");
        eq(40L, g.drainGone(), "捨てた中の一番大きい番号");
        eq(0L, g.drainGone(), "読むと 0 に戻る");
        g.put(new K("k50", true, true));
        g.put(new K("p51", true, false));
        g.clear();
        eq(51L, g.drainGone(), "全部捨てた時も番号を残す（JPEG へ戻る時に受けたと言える）");
        // 描く面が替わった＝戻す担当を起こす（置いた画像が無くても待たずに null で戻る・1回だけ）
        long t0 = System.nanoTime();
        g.poke();
        ok(g.take(5000) == null && System.nanoTime() - t0 < 1000000000L, "起こされたら待たずに戻る");
        t0 = System.nanoTime();
        ok(g.take(60) == null && System.nanoTime() - t0 >= 50000000L, "起こしは1回だけ（次はふつうに待つ）");
        g.put(new K("k60", true, true));
        g.poke();
        eq("k60", g.take(100).name, "置いた絵があれば起こしより先に渡す");
        // 5c: 帯の下の範囲（スマホの横 2246×1000 px のパネル・帯の下 160px から・右の列 150px を除く）
        Screen.View v = new Screen.View();
        v.size(2246, 1000);
        v.image(1600, 1000);
        v.area(0, 160, 2246 - 150, 1000);
        float[] d = v.dst();
        near(160f, d[1], "絵の上は帯の下から（重ならない）");
        ok(d[3] <= 1000.5f && d[2] <= 2096.5f, "範囲の中に収まる");
        int[] at = v.toImage((d[0] + d[2]) / 2, (d[1] + d[3]) / 2);
        ok(at != null && Math.abs(at[0] - 800) <= 1 && Math.abs(at[1] - 500) <= 1, "範囲の真ん中を叩く＝PC の絵の真ん中");
        at = v.toImage(d[0] + 1, d[1] + 1);
        ok(at != null && at[0] <= 1 && at[1] <= 1, "絵の左上の隅");
        eq(null, v.toImage((d[0] + d[2]) / 2, 100), "帯の所は押さない");
        v.pinch((d[0] + d[2]) / 2, (d[1] + d[3]) / 2, (d[0] + d[2]) / 2, (d[1] + d[3]) / 2, 2f);
        at = v.toImage((d[0] + d[2]) / 2, (d[1] + d[3]) / 2);
        ok(at != null && Math.abs(at[0] - 800) <= 1 && Math.abs(at[1] - 500) <= 1, "範囲の真ん中で拡大しても真ん中の点は同じ");
        float[] ar = v.areaRect();
        int[] tl = v.toImage(ar[0] + 0.5f, ar[1] + 0.5f);
        ok(tl != null && tl[0] >= 0 && tl[1] >= 0, "拡大して隅へ寄せても範囲の左上は絵の中（余白を出さない）");
        // スマホの縦（1080×2200 px）: 画像は帯と「画面」のボタンの下から全幅
        ok(Screen.View.fitOf(1080, 2200 - 300, 1600, 1000) > Screen.View.fitOf(1080 - 150, 2200 - 160, 1600, 1000), "縦は全幅の方が大きく映る");
        ok(Screen.View.fitOf(2246 - 150, 1000 - 160, 1600, 1000) > Screen.View.fitOf(2246, 1000 - 300, 1600, 1000), "横は右の列を除く方が大きく映る");
        // 説明の字の折り返し（1字＝10 の幅）
        java.util.function.ToDoubleFunction<String> w10 = s -> s.length() * 10.0;
        eq("[なぞる＝カーソル・叩く＝左]", Screen.wrap("なぞる＝カーソル・叩く＝左", w10, 400).toString(), "収まれば1行");
        eq("[なぞる＝カーソル・, 叩く＝左・, 2本で叩く＝右]", Screen.wrap("なぞる＝カーソル・叩く＝左・2本で叩く＝右", w10, 100).toString(),
                "収まらなければ「・」で折る（中黒は前の行に残す）");
        eq("[]", Screen.wrap(null, w10, 100).toString(), "null は空");
    }

    // ---- 戻す担当の受け渡し（一番新しい画像だけ）と測り

    static void screenLatest() {
        try {
            Screen.Latest<String> q = new Screen.Latest<>();
            eq(null, q.take(10), "何も無ければ待って null");
            q.put("a");
            q.put("b");
            q.put("c");
            eq("c", q.take(10), "一番新しい物だけ");
            eq(2, q.drainDropped(), "捨てた数");
            eq(0, q.drainDropped(), "読むと 0");
            eq(null, q.take(0), "取った後は空");
            final Screen.Latest<String> q2 = new Screen.Latest<>();
            Thread t = new Thread(() -> {
                try {
                    Thread.sleep(50);
                } catch (InterruptedException ignored) {
                }
                q2.put("x");
            });
            t.start();
            eq("x", q2.take(2000), "待っている間に来た物を取る");
            t.join();
            ok(q2.isEmpty(), "取った後は空");
            q2.put("y");
            ok(!q2.isEmpty(), "置いた後は空でない（戻す糸が終わる前に確かめる）");
            q2.clear();
            eq(null, q2.take(0), "clear で捨てる");
        } catch (InterruptedException e) {
            throw new AssertionError(e);
        }
        Screen.Stats s = new Screen.Stats();
        eq(null, s.line(0), "まだ何も無ければ出さない");
        s.recv(1000, 100 * 1024);
        eq(null, s.line(2000), "5 秒たつまで出さない");
        for (int i = 1; i < 50; i++) s.recv(1000 + i * 100, 100 * 1024);
        for (int i = 0; i < 40; i++) s.shown(20 + i % 3, 30, 1991, 2240);
        s.dropped(10);
        String line = s.line(6000);
        ok(line != null && line.contains("受け 10.0 枚") && line.contains("見せ 8.0 枚") && line.contains("捨て 10")
                && line.contains("最大 22 ms") && line.contains("1991x2240"), "5 秒の1行: " + line);
        eq(null, s.line(6001), "出したら数え直す");
    }

    // ---- TLS

    static X509Certificate cert(String path) throws Exception {
        String pem = new String(Files.readAllBytes(Paths.get(path)), StandardCharsets.US_ASCII);
        String b64 = pem.replaceAll("-----[A-Z ]+-----", "").replaceAll("\\s", "");
        return (X509Certificate) CertificateFactory.getInstance("X.509")
                .generateCertificate(new ByteArrayInputStream(Base64.getDecoder().decode(b64)));
    }

    static void tls(String dir) throws Exception {
        X509Certificate c = cert(dir + "/test-cert.pem");
        eq(TEST_PIN, Tls.pin(c.getEncoded()), "証明書の値が Python と同じ");
        ok(!TEST_PIN.equals(Tls.pin(cert(dir + "/other-cert.pem").getEncoded())), "別の証明書は違う値");
    }

    // ---- Bluetooth の報告

    static void hid() {
        byte[] d = Hid.DESCRIPTOR;
        int open = 0;
        for (int i = 0; i < d.length; i++) {
            if ((d[i] & 0xff) == 0xA1) open++;
            if ((d[i] & 0xff) == 0xC0) open--;
        }
        eq(0, open, "報告の形の括弧が閉じている");
        eq("0200280000000000", hex(Hid.keyboard(0x02, 0x28)), "キーボードの報告 8 バイト（修飾・予備・キー）");
        eq("0000000000000000", hex(Hid.keysUp()), "全部離す（キーボード）");
        eq("01fc030000", hex(Hid.mouse(1, -4, 3, 0)), "マウスの報告（ボタン・X・Y・ホイール）");
        List<byte[]> mv = Hid.moves(0, 300, -10);
        eq(3, mv.size(), "大きな動きは −127〜127 に分ける");
        int sx = 0, sy = 0;
        for (byte[] m : mv) {
            sx += m[1];
            sy += m[2];
            ok(m[1] >= -127 && m[1] <= 127, "1回の動きは 127 まで");
        }
        eq(300, sx, "分けても X の合計は同じ");
        eq(-10, sy, "分けても Y の合計は同じ");
        eq(0x2B | Hid.MOD_ALT << 8, Hid.namedKey("alttab"), "Alt+Tab");
        eq(0x35, Hid.namedKey("zenkaku"), "半角/全角");
        eq(-1, Hid.namedKey("f4"), "知らないキー");

        Hid.Keymap jis = Hid.Keymap.jis(), us = Hid.Keymap.us();
        // JIS（PC の配列）:以前の6 で押さえる字
        eq(Hid.INTL1, jis.code('\\'), "JIS の \\ は International1（ろ）");
        eq(Hid.MOD_SHIFT << 8 | Hid.INTL1, jis.code('_'), "JIS の _ は Shift+International1");
        eq(Hid.INTL3, jis.code('¥'), "JIS の ¥ は International3");
        eq(Hid.MOD_SHIFT << 8 | Hid.INTL3, jis.code('|'), "JIS の | は Shift+International3");
        eq(0x2F, jis.code('@'), "JIS の @");
        eq(Hid.MOD_SHIFT << 8 | 0x2F, jis.code('`'), "JIS の `");
        eq(Hid.MOD_SHIFT << 8 | 0x2E, jis.code('~'), "JIS の ~");
        eq(Hid.MOD_SHIFT << 8 | 0x1F, jis.code('"'), "JIS の \" は Shift+2");
        eq(Hid.MOD_SHIFT << 8 | 0x24, jis.code('\''), "JIS の ' は Shift+7");
        eq(Hid.MOD_SHIFT << 8 | 0x34, jis.code('*'), "JIS の * は Shift+:");
        eq(Hid.MOD_SHIFT << 8 | 0x2D, jis.code('='), "JIS の = は Shift+-");
        // US
        eq(0x31, us.code('\\'), "US の \\");
        eq(Hid.MOD_SHIFT << 8 | 0x1F, us.code('@'), "US の @ は Shift+2");
        eq(Hid.MOD_SHIFT << 8 | 0x34, us.code('"'), "US の \"");
        eq(0x34, us.code('\''), "US の '");
        eq(Hid.MOD_SHIFT << 8 | 0x35, us.code('~'), "US の ~");
        eq(-1, us.code('¥'), "US に ¥ は無い");
        // 印字できる ASCII は全部どちらの表にもある（JIS の ¥ 以外）
        for (char c = 0x20; c < 0x7F; c++) {
            ok(jis.code(c) >= 0, "JIS に " + c);
            ok(us.code(c) >= 0, "US に " + c);
        }
        eq(null, Hid.typing("あ", jis), "日本語は断る");
        eq(null, Hid.typing("ok😀", jis), "絵文字は断る（1字でもあれば何も送らない）");
        List<byte[]> t = Hid.typing("aa", jis);
        eq(4, t.size(), "1字ごとに押して離す");
        eq("0000040000000000", hex(t.get(0)), "a を押す");
        eq("0000000000000000", hex(t.get(1)), "離す");
        eq("0000040000000000", hex(t.get(2)), "同じ字の2回目の前に離しが入る");
        eq("0200040000000000", hex(Hid.typing("A", jis).get(0)), "大文字は Shift");
    }

    // ---- 送る口

    static class FakeTcp implements Out.Tcp {
        boolean up = true;
        final List<String> sent = new ArrayList<>();
        int calls;

        public boolean up() {
            return up;
        }

        public boolean send(String cmd) {
            calls++;
            sent.add(cmd);
            return up;
        }

        public void move(int dx, int dy) {
            calls++;
            sent.add("move " + dx + " " + dy);
        }
    }

    static class FakeBt implements Out.Bt {
        boolean up = true;
        int failUps;   // 離す報告をこの回数だけ断る
        final List<String> sent = new ArrayList<>();
        int calls;

        public boolean up() {
            return up;
        }

        public boolean report(int id, byte[] data) {
            calls++;
            boolean release = id == Hid.MOUSE ? (data[0] == 0 && data[1] == 0 && data[2] == 0 && data[3] == 0)
                    : Arrays.equals(data, Hid.keysUp());
            if (release && failUps > 0) {
                failUps--;
                sent.add(id + ":" + hex(data) + "!");
                return false;
            }
            sent.add(id + ":" + hex(data));
            return up;
        }

        int drops = 0, dropAt = -1;   // drop を呼んだ回数と、その時までに送った数

        public void drop() {
            drops++;
            dropAt = sent.size();
        }
    }

    static void readOnlyAgents() {
        FakeTcp usb = new FakeTcp() {
            public boolean choices() { return true; }
            public boolean conv() { return true; }
            public boolean agents() { return true; }
        };
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() { return true; }
            public boolean conv() { return true; }
            public boolean agentsReadOnly() { return true; }
        };
        Out o = new Out(usb, wifi, new FakeBt(), Runnable::run, System::currentTimeMillis);
        o.setRoute(Out.Route.USB);
        ok(o.canAgents() && o.canScanAgents(), "作れる接続先では両方出る");
        eq(Out.Res.OK, o.conv("anew claude eA"), "作れる接続先へは新規会話を送れる");
        o.setRoute(Out.Route.WIFI);
        ok(!o.canAgents() && o.canScanAgents(), "会話専用の接続先へ切り替えると新規会話は出ない");
        eq(Out.Res.OK, o.conv("agents"), "会話専用の接続先に CLI の有無を聞ける");
        eq(Out.Res.DOWN, o.conv("anew claude eA"), "会話専用の接続先には新規会話を送らない");
        ok(wifi.sent.contains("agents") && !wifi.sent.contains("anew claude eA"), "接続先ごとの送信内容");
    }

    static void out() {
        final long[] now = {1000};
        FakeTcp usb = new FakeTcp(), wifi = new FakeTcp();
        FakeBt bt = new FakeBt();
        Out o = new Out(usb, wifi, bt, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return now[0];
            }
        });
        eq(Out.Res.DOWN, o.click('l'), "道が無ければ送らない");
        o.setRoute(Out.Route.USB);
        eq(Out.Res.OK, o.click('l'), "USB へ送る");
        eq("[click l]", usb.sent.toString(), "USB は命令の行");
        eq(Out.Res.OK, o.down(), "押したまま");
        ok(o.holding(), "押したまま中");
        // 道を変える時は前の道で全部離す（押したままを持ち越さない）
        o.setRoute(Out.Route.WIFI);
        eq("release", usb.sent.get(usb.sent.size() - 1), "前の道（USB）で release");
        ok(!o.holding(), "持ち越さない");
        eq(Out.Res.OK, o.text("あ😀"), "Wi-Fi は日本語も送れる");
        ok(wifi.sent.get(0).startsWith("text "), "Wi-Fi は text 命令");

        // Bluetooth
        o.setRoute(Out.Route.BT);
        eq("release", wifi.sent.get(wifi.sent.size() - 1), "前の道（Wi-Fi）で release");
        bt.sent.clear();
        eq(Out.Res.NOT_ASCII, o.text("こんにちは"), "Bluetooth は日本語を断る");
        eq(0, bt.sent.size(), "断った時は何も送らない");
        eq(Out.Res.OK, o.text("Hi"), "ASCII は送る");
        eq("[1:02000b0000000000, 1:0000000000000000, 1:00000c0000000000, 1:0000000000000000]", bt.sent.toString(), "H と i を押して離す");
        bt.sent.clear();
        o.click('r');
        eq("[2:0200000000, 2:0000000000]", bt.sent.toString(), "右クリック＝押して離す");
        bt.sent.clear();
        o.move(200, 0);
        eq(0, bt.sent.size(), "Bluetooth の動きはすぐには送らない（送り係がまとめる）");
        eq(2, o.flushBt(), "大きな動きは同じ回に2つに分ける（離した後に滑り続けない）");
        eq(0, o.flushBt(), "もう無い");
        eq("[2:007f000000, 2:0049000000]", bt.sent.toString(), "200＝127＋73 に分ける");
        bt.sent.clear();
        o.hwheel(-2);
        o.flushBt();
        eq("[2:00000000fe]", bt.sent.toString(), "横スクロールは AC Pan（5 バイト目）");
        bt.sent.clear();
        o.key("alttab");
        eq("[1:04002b0000000000, 1:0000000000000000]", bt.sent.toString(), "Alt+Tab");
        // 離すのを断られたら送り直す
        bt.sent.clear();
        bt.failUps = 1;
        o.click('l');
        eq("[2:0100000000, 2:0000000000!, 2:0000000000]", bt.sent.toString(), "離すを送り直す");
        // 押したままの時間切れ（20 秒）
        final int[] rel = {0};
        o.setListener(new Out.Listener() {
            public void released() {
                rel[0]++;
            }
        });
        o.down();
        now[0] += 10000;
        ok(!o.tick(), "10 秒では離さない");
        o.move(1, 0);            // 動かせば数え直し
        now[0] += 15000;
        ok(!o.tick(), "動かした後 15 秒では離さない");
        now[0] += 6000;
        bt.sent.clear();
        ok(o.tick(), "動かさず 20 秒で離す");
        eq("[2:0000000000]", bt.sent.toString(), "全部離す報告");
        eq(1, rel[0], "時間切れを知らせる");
        ok(!o.holding(), "押したまま中が戻る");

        // ---- 並べ替えの間は Link.send・sendReport が一度も呼ばれない（以前の10）
        o.down();
        bt.sent.clear();
        o.setEditing(true);
        ok(bt.sent.contains("2:0000000000") && bt.sent.contains("1:0000000000000000"), "入る時に全部離す（マウスとキーボード）");
        int btCalls = bt.calls, usbCalls = usb.calls, wifiCalls = wifi.calls;
        for (Out.Route r : new Out.Route[]{Out.Route.BT, Out.Route.USB, Out.Route.WIFI}) {
            o.setRoute(r);
            eq(Out.Res.EDITING, o.move(5, 5), "並べ替え中の動き");
            eq(Out.Res.EDITING, o.click('l'), "並べ替え中のクリック");
            eq(Out.Res.EDITING, o.down(), "並べ替え中の押したまま");
            eq(Out.Res.EDITING, o.up(), "並べ替え中の離す");
            eq(Out.Res.EDITING, o.wheel(3), "並べ替え中のスクロール");
            eq(Out.Res.EDITING, o.hwheel(3), "並べ替え中の横スクロール");
            eq(Out.Res.EDITING, o.key("enter"), "並べ替え中のキー");
            eq(Out.Res.EDITING, o.text("abc"), "並べ替え中の文字");
            o.releaseAll();
            o.tick();
        }
        eq(btCalls, bt.calls, "並べ替えの間 sendReport は呼ばれない");
        eq(usbCalls, usb.calls, "並べ替えの間 USB の Link.send は呼ばれない");
        eq(wifiCalls, wifi.calls, "並べ替えの間 Wi-Fi の Link.send は呼ばれない");
        o.setEditing(false);
        eq(btCalls, bt.calls, "抜ける時も何も送らない");
        eq(usbCalls + wifiCalls, usb.calls + wifi.calls, "抜ける時も何も送らない（TCP）");
        eq(Out.Res.OK, o.click('l'), "抜けたら送れる");

        // 文字を送っている途中で道が変わったら止めて離す
        final List<Runnable> later = new ArrayList<>();
        FakeBt bt2 = new FakeBt();
        Out o2 = new Out(new FakeTcp(), new FakeTcp(), bt2, new Out.Runner() {
            public void run(Runnable r) {
                later.add(r);
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o2.setRoute(Out.Route.BT);
        o2.text("abcdef");
        o2.setRoute(Out.Route.USB);
        bt2.sent.clear();
        later.get(0).run();
        eq(0, bt2.sent.size(), "道が変わった後は送りかけの文字を送らない");
        bt.up = false;
        o.setRoute(Out.Route.BT);
        eq(Out.Res.DOWN, o.click('l'), "Bluetooth がつながっていなければ DOWN");

        // 1: USB で押したまま中に切れたら、押したまま中を下ろす（道の切り替えが止まったままにならない）
        FakeTcp u3 = new FakeTcp();
        Out o3 = new Out(u3, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o3.setRoute(Out.Route.USB);
        o3.down();
        ok(o3.holding(), "押したまま中");
        u3.up = false;
        eq(Out.Res.DOWN, o3.up(), "切れていれば離すも送れない");
        o3.lost();
        ok(!o3.holding(), "切れたら押したまま中を下ろす");
        Router rr = new Router();
        rr.decide(0, Router.Mode.AUTO, st(true, true, false));
        Router.Status hs = st(false, true, false);
        hs.held = o3.holding();
        rr.decide(1000, Router.Mode.AUTO, hs);
        eq(Out.Route.WIFI, rr.decide(7000, Router.Mode.AUTO, hs), "下ろした後は Wi-Fi へ移れる");

        // Bluetooth では「送ったあと Enter」を付けない（ロック画面でサインインの失敗を数えない）
        final List<Runnable> q = new ArrayList<>();
        FakeBt b4 = new FakeBt();
        Out o4 = new Out(new FakeTcp(), new FakeTcp(), b4, new Out.Runner() {
            public void run(Runnable r) {
                q.add(r);
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o4.setRoute(Out.Route.BT);
        b4.sent.clear();
        eq(Out.Res.OK, o4.text("ab", true), "文字（Enter を頼んでも）");
        eq(0, b4.sent.size(), "まだ列の中");
        q.get(0).run();
        ok(!b4.sent.contains("1:0000280000000000"), "Bluetooth では Enter（0x28）を送らない（" + b4.sent + "）");
        eq(4, b4.sent.size(), "a と b を押して離すだけ");
        b4.sent.clear();
        o4.key("enter");
        ok(b4.sent.contains("1:0000280000000000"), "明示の Enter のキーは今までどおり");
        FakeTcp t5 = new FakeTcp();
        Out o5 = new Out(t5, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o5.setRoute(Out.Route.USB);
        o5.text("ab", true);
        eq("[text YWI, key enter]", t5.sent.toString(), "USB は text の後に key enter");

        // 5: 離す報告が3回とも断られたら、tick で通るまで送り直す
        FakeBt b6 = new FakeBt();
        Out o6 = new Out(new FakeTcp(), new FakeTcp(), b6, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o6.setRoute(Out.Route.BT);
        b6.failUps = 3;
        o6.key("enter");
        ok(o6.dirty(), "離しそこねた印");
        b6.failUps = 1;
        o6.tick();
        ok(o6.dirty(), "まだ通らなければ印は残る");
        b6.sent.clear();
        o6.tick();
        ok(!o6.dirty(), "通ったら印を下ろす");
        ok(b6.sent.contains("1:0000000000000000") && b6.sent.contains("2:0000000000"), "キーボードとマウスの両方を離す");
        pump();
        awake();
        fine();
        accel();
        ptp();
        sdp();
        ctrl();
        twoHand();
        addrs();
        edge();
        pull();
        pull19();
        drawer19();
        caret();
        erase();
        bar();
        tap3();
        ctrlEnter();
        gesture162();
        out162();
        dim();
        labels();
        hogp();
    }

    // ---- BLE の HID（HOGP）

    static Hogp.Report rep(List<Hogp.Report> t, int id, int type) {
        Hogp.Report r = Hogp.find(t, id, type);
        if (r == null) throw new AssertionError("表に無い: " + id + "/" + type + "（" + t + "）");
        return r;
    }

    /** Report Map を HID の項目として読んだ表・Out が送る長さ・送りの列・CCCD の覚え方。 */
    static void hogp() {
        // 表（マウスの形＝既定）
        List<Hogp.Report> t = Hogp.reports(Hid.DESCRIPTOR);
        eq("[入力1:8, 出力1:1, 入力2:5, Feature2:1]", t.toString(), "報告の表（キー・LED・マウス・倍率）が出てきた順");
        eq(Hid.KB_LEN, rep(t, Hid.KEYBOARD, Hogp.INPUT).len, "キーボードの入力＝Hid.KB_LEN");
        eq(Hid.MOUSE_LEN, rep(t, Hid.MOUSE, Hogp.INPUT).len, "マウスの入力＝Hid.MOUSE_LEN");
        eq(Hid.FEATURE_LEN, rep(t, Hid.MOUSE, Hogp.FEATURE).len, "倍率の Feature＝Hid.FEATURE_LEN");
        eq(1, rep(t, Hid.KEYBOARD, Hogp.OUTPUT).len, "LED の戻り＝1 バイト");
        ok(Hogp.find(t, Ptp.ID_INPUT, Hogp.INPUT) == null, "マウスの形にタッチパッドは無い");
        ok(Hogp.fits(Hid.DESCRIPTOR), "マウスの形は BLE で出せる（" + Hid.DESCRIPTOR.length + " バイト）");
        java.util.Map<String, Integer> m = bits(Hid.DESCRIPTOR);   // 試験の読み手と同じ答え
        for (Hogp.Report r : t) {
            String k = (r.type == Hogp.INPUT ? "in" : r.type == Hogp.OUTPUT ? "out" : "feat") + r.id;
            eq(m.get(k), r.len * 8, "試験の読み手と同じビット数（" + k + "）");
        }
        eq("0101", hex(Hogp.ref(rep(t, Hid.KEYBOARD, Hogp.INPUT))), "Report Reference: キー入力＝{1, 入力}");
        eq("0102", hex(Hogp.ref(rep(t, Hid.KEYBOARD, Hogp.OUTPUT))), "Report Reference: LED＝{1, 出力}");
        eq("0201", hex(Hogp.ref(rep(t, Hid.MOUSE, Hogp.INPUT))), "Report Reference: マウス入力＝{2, 入力}");
        eq("0203", hex(Hogp.ref(rep(t, Hid.MOUSE, Hogp.FEATURE))), "Report Reference: 倍率＝{2, Feature}");
        eq("11010002", hex(Hogp.HID_INFO), "HID Information（1.11・国 0・NormallyConnectable）＝試しと同じ");

        // 表（タッチパッド付きの形）: BLE なら Android の版に関わらず出せる大きさ（Report Map は ATT の値 512 まで・入力は1通 20 バイトまで）
        List<Hogp.Report> tp = Hogp.reports(Hid.DESCRIPTOR_PTP);
        eq(Ptp.LEN, rep(tp, Ptp.ID_INPUT, Hogp.INPUT).len, "タッチパッドの入力＝Ptp.LEN");
        eq(1, rep(tp, Ptp.ID_CAPS, Hogp.FEATURE).len, "指の数・板の種類＝1 バイト");
        eq(256, rep(tp, Ptp.ID_HQA, Hogp.FEATURE).len, "認証の塊＝256 バイト");
        eq(1, rep(tp, Ptp.ID_MODE, Hogp.FEATURE).len, "Input Mode＝1 バイト");
        eq(1, rep(tp, Ptp.ID_SWITCH, Hogp.FEATURE).len, "Surface・Button switch＝1 バイト");
        eq(Hid.MOUSE_LEN, rep(tp, Hid.MOUSE, Hogp.INPUT).len, "タッチパッドの形のマウスも 5 バイト（Out は同じ報告を送る）");
        ok(Hogp.find(tp, Hid.MOUSE, Hogp.FEATURE) == null, "タッチパッドの形のマウスに倍率は無い");
        ok(Hogp.fits(Hid.DESCRIPTOR_PTP), "タッチパッド付きの形（" + Hid.DESCRIPTOR_PTP.length + " バイト）も BLE で出せる");
        for (Hogp.Report r : tp) if (r.type == Hogp.INPUT) ok(r.len <= Hogp.MAX_NOTIFY, "入力は MTU 23 の通知に載る（" + r + "）");
        Ptp pf = new Ptp();
        for (Hogp.Report r : tp) {   // タッチパッドの Feature を読まれた時に返す値の長さも表と同じ
            if (r.type == Hogp.FEATURE && r.id != Hid.MOUSE) eq(r.len, pf.feature(r.id).length, "Feature " + r.id + " の返事の長さ");
        }

        // 読めない形は断る
        boolean threw = false;
        try {
            Hogp.reports(new byte[]{(byte) 0x85, 0x01, 0x75, 0x03, (byte) 0x95, 0x01, (byte) 0x81, 0x02});
        } catch (IllegalArgumentException e) {
            threw = true;
        }
        ok(threw, "8 ビットに揃わない報告は断る");
        threw = false;
        try {
            Hogp.reports(new byte[]{0x75, 0x08, (byte) 0x95, 0x01, (byte) 0x81, 0x02});
        } catch (IllegalArgumentException e) {
            threw = true;
        }
        ok(threw, "印（Report ID）の無い報告は断る");
        threw = false;
        try {
            Hogp.reports(new byte[]{(byte) 0xA1, 0x01, 0x75});
        } catch (IllegalArgumentException e) {
            threw = true;
        }
        ok(threw, "途中で切れた形は断る");
        ok(!Hogp.fits(new byte[Hogp.MAX_VALUE + 1]), "512 バイトを超える形は出せない");

        // Out が BLE の道で送る報告は、印ごとに表の入力の長さと同じ（HOGP は印を中身に入れない＝Out の data も印なし）
        FakeBt b = new FakeBt();
        Out o = new Out(new FakeTcp(), new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 1000;
            }
        });
        o.setRoute(Out.Route.BT);
        o.click('l');
        o.click('r');
        o.down();
        o.move(300, -5);
        o.flushBt();
        o.up();
        o.wheel(3);
        o.hwheel(-2);
        o.scrollFine(240, -360);
        o.flushBt();
        o.key("enter");
        o.key("alttab");
        o.setCtrl(Out.CTRL_ONCE);
        o.key("left");
        o.setShift(Out.CTRL_LOCK);
        o.text("Ab|~");
        o.setShift(Out.CTRL_OFF);
        o.releaseAll();
        ok(b.sent.size() >= 20, "いろいろ送った（" + b.sent.size() + "）");
        java.util.Set<Integer> ids = new java.util.TreeSet<>();
        for (String s : b.sent) {
            int id = Integer.parseInt(s.substring(0, s.indexOf(':')));
            int len = (s.length() - s.indexOf(':') - 1) / 2;
            eq(rep(t, id, Hogp.INPUT).len, len, "送った報告の長さが表と同じ（" + s + "）");
            ids.add(id);
        }
        eq("[1, 2]", ids.toString(), "キーボードとマウスの両方を送った");
        // 全部離す時は、列に残った物を捨ててから離す報告を送る（押したまま切れても次に押されない）
        b.sent.clear();
        b.drops = 0;
        o.down();
        o.releaseAll();
        eq(1, b.drops, "全部離すで列を捨てる");
        eq(1, b.dropAt, "捨てるのは離す報告より前（押した1通の後）");
        ok(b.sent.get(b.sent.size() - 1).equals("1:0000000000000000") && b.sent.contains("2:0000000000"), "その後に全部離す（" + b.sent + "）");

        // 送りの列
        Hogp.Queue q = new Hogp.Queue(8);
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 1, 1, 0)), "積む");
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 2, 2, 0)), "積む");
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 3, 3, 1)), "積む");
        eq(2, q.size(), "動きだけの続きは足し合わせる（最初の1通は捨てた後の始まり＝足さない）");
        ok(q.add(Hid.MOUSE, Hid.mouse(1, 0, 0, 0)), "押す");
        ok(q.add(Hid.MOUSE, Hid.mouse(1, 4, 0, 0)), "押したまま動く");
        eq(4, q.size(), "押すの報告には動きを足さない（押す所がずれない）");
        ok(q.add(Hid.MOUSE, Hid.mouse(1, 1, -1, 0)), "押したまま動く");
        eq(4, q.size(), "押したままの動きどうしは足す");
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 0, 0, 0)), "離す");
        ok(q.add(Hid.KEYBOARD, Hid.keyboard(0, 0x04)), "キーを押す");
        ok(q.add(Hid.KEYBOARD, Hid.keysUp()), "キーを離す");
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 5, 0, 0)), "キーの後の動き");
        eq(8, q.size(), "キーの報告の後ろには新しく積む（キーの押す・離すは上書きしない）");
        ok(!q.add(Hid.KEYBOARD, Hid.keyboard(0, 0x05)), "溢れたら（離す報告でなければ）断る");
        ok(q.add(Hid.MOUSE, Hid.mouse(0, 1, 0, 0)), "溢れていても最後の動きには足せる");
        eq(1L, q.stats()[1], "溢れの数");
        String[] want = {"0001010000", "0005050100", "0100000000", "0105ff0000", "0000000000", "0000040000000000", "0000000000000000", "0006000000"};
        for (int i = 0; i < want.length; i++) {
            Hogp.Item it = q.poll();
            eq(want[i], hex(it.data()), "順に出る（" + i + "）");
        }
        ok(q.poll() == null, "空になる");
        // 足すと範囲を超える時は別の1通
        Hogp.Queue q2 = new Hogp.Queue();
        q2.add(Hid.MOUSE, Hid.mouse(0, 0, 0, 0));
        q2.add(Hid.MOUSE, Hid.mouse(0, 100, 0, 0));
        q2.add(Hid.MOUSE, Hid.mouse(0, 100, 0, 0));
        eq(3, q2.size(), "合わせて 127 を超えるなら足さない");
        q2.add(Hid.MOUSE, Hid.mouse(0, -50, 0, 0));
        eq(3, q2.size(), "範囲に入るなら足す");
        // 送れなかった1通は頭へ戻す
        Hogp.Item first = q2.poll();
        q2.pushFront(first);
        eq(3, q2.size(), "頭へ戻した");
        eq("0000000000", hex(q2.poll().data()), "戻した1通が先に出る");
        // drop: キーボード・マウスだけ捨て、タッチパッドの指は残す
        Hogp.Queue q3 = new Hogp.Queue();
        q3.add(Hid.KEYBOARD, Hid.keyboard(0, 0x04));
        q3.add(Ptp.ID_INPUT, new byte[Ptp.LEN]);
        q3.add(Hid.MOUSE, Hid.mouse(1, 0, 0, 0));
        q3.drop(Hid.KEYBOARD);
        q3.drop(Hid.MOUSE);
        eq(1, q3.size(), "タッチパッドの指だけ残る");
        eq(Ptp.ID_INPUT, q3.poll().id, "残ったのはタッチパッドの指");
        q3.add(Hid.MOUSE, Hid.mouse(0, 1, 0, 0));
        q3.add(Hid.MOUSE, Hid.mouse(0, 1, 0, 0));
        eq(2, q3.size(), "捨てた後の最初の動きには足さない（前のボタンを覚え直す）");
        q3.clear();
        eq(0, q3.size(), "全部捨てる");
        ok(!q3.add(Hid.MOUSE, null), "中身の無い報告は積まない");

        // 離す報告の見分け・溢れていても積む
        ok(Hogp.Queue.isRelease(Hid.KEYBOARD, Hid.keysUp(), 0), "キーボードの全部 0 は離す報告");
        // Ctrl を残してキーを離す報告も離す報告（捨てると Enter が押されたまま）
        ok(Hogp.Queue.isRelease(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL, 0), 0), "Ctrl を残してキーを離すのも離す報告");
        ok(!Hogp.Queue.isRelease(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL, Hid.ENTER), 0), "Ctrl＋Enter を押すのは離す報告ではない");
        ok(!Hogp.Queue.isRelease(Hid.KEYBOARD, Hid.keyboard(0, Hid.ENTER), 0), "Enter を押すのは離す報告ではない");
        ok(Hogp.Queue.isRelease(Hid.MOUSE, Hid.mouse(0, 0, 0, 0), 1), "押していた後のボタン 0 は離す報告");
        ok(Hogp.Queue.isRelease(Hid.MOUSE, Hid.mouse(0, 3, 0, 0), -1), "前が分からない時のボタン 0 も離す報告（捨てない側に倒す）");
        ok(!Hogp.Queue.isRelease(Hid.MOUSE, Hid.mouse(0, 3, 0, 0), 0), "離した後の動きは離す報告ではない");
        Hogp.Queue q4 = new Hogp.Queue(2);
        q4.add(Hid.MOUSE, Hid.mouse(1, 0, 0, 0));
        q4.add(Hid.MOUSE, Hid.mouse(1, 5, 0, 0));
        ok(!q4.add(Hid.KEYBOARD, Hid.keyboard(0, 4)), "溢れたらキーを押すは断る");
        ok(q4.add(Hid.MOUSE, Hid.mouse(0, 0, 0, 0)), "離す報告は溢れていても積む");
        ok(q4.add(Hid.KEYBOARD, Hid.keysUp()), "キーを離すも積む");
        eq(4, q4.size(), "上限を超えたのは離す報告だけ");
        q4.poll();
        q4.poll();
        ok(q4.poll().release && q4.poll().release, "離す報告の印が付いている");
        for (int i = 0; i < Hogp.Queue.RELEASE_ROOM + 5; i++) q4.add(Hid.KEYBOARD, Hid.keysUp());
        eq(2 + Hogp.Queue.RELEASE_ROOM, q4.size(), "離す報告の余りにも上限がある");
        // 固定の Ctrl の時の Ctrl＋Enter の離し（Ctrl は残す）も溢れていても積む
        Hogp.Queue q5 = new Hogp.Queue(1);
        q5.add(Hid.MOUSE, Hid.mouse(1, 0, 0, 0));
        ok(!q5.add(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL, Hid.ENTER)), "溢れたら Ctrl＋Enter を押すは断る");
        ok(q5.add(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL, 0)), "Ctrl を残して Enter を離すは溢れていても積む（押されたままにしない）");
        q5.poll();
        ok(q5.poll().release, "Ctrl を残す離しにも離す報告の印");

        // BLE が離す報告を捨てたら、Out は tick で全部離すを送り直す
        final boolean[] lostFlag = {false};
        FakeBt bl = new FakeBt() {
            public boolean releaseLost() {
                boolean v = lostFlag[0];
                lostFlag[0] = false;
                return v;
            }
        };
        Out ol = new Out(new FakeTcp(), new FakeTcp(), bl, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 1000;
            }
        });
        ol.setRoute(Out.Route.BT);
        ol.click('l');
        bl.sent.clear();
        ol.tick();
        eq(0, bl.sent.size(), "知らせが無ければ何も送らない");
        lostFlag[0] = true;
        ol.tick();
        ok(bl.sent.contains("2:0000000000") && bl.sent.contains("1:0000000000000000"), "離す報告を捨てた知らせで全部離すを送り直す（" + bl.sent + "）");
        ok(!ol.dirty(), "通ったら汚れの印は下りる");

        // 文字の担当は BLE の列が長い間は待つ
        final int[] backlogLeft = {3};
        final int[] backlogCalls = {0};
        FakeBt bb = new FakeBt() {
            public int backlog() {
                backlogCalls[0]++;
                return backlogLeft[0]-- > 0 ? Out.BACKLOG_MAX + 1 : 0;
            }
        };
        Out ob = new Out(new FakeTcp(), new FakeTcp(), bb, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 1000;
            }
        });
        ob.setRoute(Out.Route.BT);
        long t0 = System.nanoTime();
        eq(Out.Res.OK, ob.text("ab"), "打つ");
        long waited = (System.nanoTime() - t0) / 1000000L;
        ok(backlogCalls[0] >= 4 + 3, "送る前に毎回列の長さを見る（" + backlogCalls[0] + " 回）");
        ok(waited >= 3 * Out.BACKLOG_STEP_MS, "列が長い間は待った（" + waited + "ms）");
        eq("[1:0000040000000000, 1:0000000000000000, 1:0000050000000000, 1:0000000000000000]", bb.sent.toString(), "待った後に全部打った");

        // CCCD の覚え方
        eq("1,2", Hogp.saveIds(Arrays.asList(2, 1, 2)), "印は並べて重ねない");
        eq("[1, 2]", Hogp.loadIds("1,2").toString(), "読み戻す");
        eq("[3, 2]", Hogp.loadIds("x,3,,300,2,3").toString(), "読めない所・範囲の外・重なりは飛ばす");
        eq("[]", Hogp.loadIds(null).toString(), "覚えていない");
        eq("", Hogp.saveIds(new ArrayList<Integer>()), "何も入れていない");
        eq("1,3", Hogp.saveIds(Hogp.loadIds("3,1")), "行って戻る");
    }

    /** 一番小さい大きさでも呼び名が 9sp 以上で入る。 */
    static void labels() {
        for (String id : Layout.IDS) {
            if (id.equals("pad") || id.equals("strip") || id.equals("text") || id.equals(Layout.STATUS)) continue;   // 字で埋めない部品
            int[] mn = Layout.minDp(id);
            float sp = Layout.fitTextSp(Layout.label(id), mn[0], mn[1], 22);
            ok(sp >= Layout.MIN_TEXT_SP, Layout.label(id) + " は下限 " + mn[0] + "×" + mn[1] + "dp でも " + sp + "sp で入る");
        }
        eq("ホールド", Layout.label("hold"), "ホールド表記（user 12/4 標準UI用語）");
        ok(Layout.fitTextSp("Enter", 200, 60, 22) == 22, "広ければ元の大きさのまま");
        ok(Layout.fitTextSp("Enter", 50, 40, 22) < 22, "狭ければ縮める");
    }

    /** Ctrl（1回・固定・切・3つの道・離しの安全網）。 */
    static void ctrl() {
        final List<Integer> heard = new ArrayList<>();
        FakeBt b = new FakeBt();
        FakeTcp u = new FakeTcp() {
            public boolean mods() {
                return modsOn;
            }

            public int conn() {
                return connNo;
            }

            public boolean paste() {
                return pasteOn;
            }

            public boolean shiftOk() {
                return shiftOn;
            }
        };
        Out o = new Out(u, new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setModListener(new Out.ModListener() {
            public void mods(int ctrl, int shift) {
                heard.add(ctrl);
            }
        });
        // Bluetooth: 1回＝次のキーにだけ Ctrl（Ctrl＋C）
        o.setRoute(Out.Route.BT);
        b.sent.clear();
        eq(Out.Res.OK, o.setCtrl(Out.CTRL_ONCE), "1回");
        eq(Out.Res.OK, o.text("c"), "c を打つ");
        eq("[1:0100000000000000, 1:0100060000000000, 1:0100000000000000, 1:0000000000000000]", b.sent.toString(),
                "Ctrl を押す → Ctrl＋c → c を離す（Ctrl は残す）→ 全部離す");
        eq(Out.CTRL_OFF, o.ctrl(), "1回の後は切");
        eq(Out.CTRL_OFF, (int) heard.get(heard.size() - 1), "画面に知らせる");
        // 固定＝何回でも・離さない
        b.sent.clear();
        o.setCtrl(Out.CTRL_LOCK);
        o.key("enter");
        o.key("enter");
        eq(Out.CTRL_LOCK, o.ctrl(), "固定のまま");
        ok(!b.sent.contains("1:0000000000000000"), "固定の間は Ctrl を離さない（" + b.sent + "）");
        ok(b.sent.contains("1:0100280000000000"), "Ctrl＋Enter");
        b.sent.clear();
        o.setCtrl(Out.CTRL_OFF);
        eq("[1:0000000000000000]", b.sent.toString(), "切で離す");
        // Ctrl＋クリック
        b.sent.clear();
        o.setCtrl(Out.CTRL_ONCE);
        o.click('l');
        eq("[1:0100000000000000, 2:0100000000, 2:0000000000, 1:0000000000000000]", b.sent.toString(), "Ctrl を押してクリックして離す");
        // Ctrl＋スクロール（1回の Ctrl は指を離すまで）
        b.sent.clear();
        o.setCtrl(Out.CTRL_ONCE);
        o.touch(true);
        o.scrollFine(240, 0);
        o.flushBt();
        o.scrollFine(240, 0);
        eq(Out.CTRL_ONCE, o.ctrl(), "なぞっている間は 1回のまま");
        o.touch(false);
        eq(Out.CTRL_OFF, o.ctrl(), "指を離したら切");
        eq("1:0100000000000000", b.sent.get(0), "最初に Ctrl");
        eq("1:0000000000000000", b.sent.get(b.sent.size() - 1), "最後に離す（溜めたスクロールを出してから）");
        ok(b.sent.indexOf("2:0000000200") > 0 && b.sent.indexOf("2:0000000200") < b.sent.size() - 1, "スクロールは Ctrl の間に出る（" + b.sent + "）");
        // 全部離す・切れた・道の切り替えで切に戻す
        o.setCtrl(Out.CTRL_LOCK);
        o.key("enter");
        b.sent.clear();
        o.releaseAll();
        eq(Out.CTRL_OFF, o.ctrl(), "全部離すで切");
        ok(b.sent.contains("1:0000000000000000"), "キーボードを離す");
        o.setCtrl(Out.CTRL_LOCK);
        o.key("enter");
        o.lost();
        eq(Out.CTRL_OFF, o.ctrl(), "切れたら切");
        o.setCtrl(Out.CTRL_LOCK);
        o.key("enter");
        o.setRoute(Out.Route.USB);
        eq(Out.CTRL_OFF, o.ctrl(), "道を替えたら切");
        // USB: サーバーが mod を言わなければ使えない・言えば mod ctrl 1/0 で挟む
        modsOn = false;
        eq(Out.Res.DOWN, o.setCtrl(Out.CTRL_ONCE), "古い受け口では使えない");
        modsOn = true;
        u.sent.clear();
        o.setCtrl(Out.CTRL_ONCE);
        o.text("v");
        eq("[mod ctrl 1, text dg, mod ctrl 0]", u.sent.toString(), "Ctrl＋v");
        u.sent.clear();
        o.setCtrl(Out.CTRL_ONCE);
        o.wheel(1);
        eq("[mod ctrl 1, wheel 1, mod ctrl 0]", u.sent.toString(), "Ctrl＋ホイール（▲▼）");
        u.sent.clear();
        o.setCtrl(Out.CTRL_ONCE);
        o.text("x", true);
        eq("[mod ctrl 1, text eA, mod ctrl 0]", u.sent.toString(), "Ctrl の時は「送ったあと Enter」を付けない");
        u.sent.clear();
        o.setCtrl(Out.CTRL_LOCK);
        o.tcpReleased();
        eq(Out.CTRL_OFF, o.ctrl(), "受け口が時間切れで離したら切");
        // Bluetooth で打ちかけの間に「1回」を使い切った・切った＝残りの文字に Ctrl を付けず、最後は Ctrl なしで終わる
        final List<Runnable> later = new ArrayList<>();
        FakeBt b2 = new FakeBt();
        Out o2 = new Out(new FakeTcp(), new FakeTcp(), b2, new Out.Runner() {
            public void run(Runnable r) {
                later.add(r);
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o2.setRoute(Out.Route.BT);
        o2.setCtrl(Out.CTRL_ONCE);
        o2.text("abc");
        o2.key("enter");   // 1回を使い切る（Ctrl＋Enter）
        for (Runnable r : later) r.run();
        eq("1:0000000000000000", b2.sent.get(b2.sent.size() - 1), "最後の報告に Ctrl が残らない（" + b2.sent + "）");
        later.clear();
        b2.sent.clear();
        o2.setCtrl(Out.CTRL_LOCK);
        o2.text("ab");
        o2.setCtrl(Out.CTRL_OFF);   // 打ちかけで切る
        for (Runnable r : later) r.run();
        eq("1:0000000000000000", b2.sent.get(b2.sent.size() - 1), "切った後の文字は Ctrl なし（" + b2.sent + "）");
        // USB・Wi-Fi で固定のままつなぎ直した＝次に使う時に mod ctrl 1 を送り直す
        Out o3 = new Out(u, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o3.setRoute(Out.Route.USB);
        u.sent.clear();
        o3.setCtrl(Out.CTRL_LOCK);
        o3.key("enter");
        connNo = 5;   // 監視が気づく前につなぎ直した
        o3.key("enter");
        eq("[mod ctrl 1, key enter, mod ctrl 1, key enter]", u.sent.toString(), "つなぎ直したら押し直す");
        connNo = 0;
        // Shift（Bluetooth は修飾 0x02・Ctrl と重ねられる・片方を切っても他方は残す）
        FakeBt b4 = new FakeBt();
        Out o4 = new Out(new FakeTcp(), new FakeTcp(), b4, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o4.setRoute(Out.Route.BT);
        o4.setShift(Out.CTRL_ONCE);
        o4.key("tab");
        eq("[1:0200000000000000, 1:02002b0000000000, 1:0200000000000000, 1:0000000000000000]", b4.sent.toString(), "Shift＋Tab（1回）");
        eq(Out.CTRL_OFF, o4.shift(), "1回の後は切");
        b4.sent.clear();
        o4.setCtrl(Out.CTRL_LOCK);
        o4.setShift(Out.CTRL_LOCK);
        o4.key("left");
        ok(b4.sent.contains("1:0300500000000000"), "Ctrl＋Shift＋←（" + b4.sent + "）");
        b4.sent.clear();
        o4.setShift(Out.CTRL_OFF);
        eq("[1:0100000000000000]", b4.sent.toString(), "Shift だけ離して Ctrl は残す");
        o4.releaseAll();
        eq(Out.CTRL_OFF, o4.ctrl(), "全部離すで Ctrl も切");
        // Bluetooth で打つ前に IME オフ（LANG2＝0x91）を押す（⚙ の入）・修飾の最中は押さない
        o4.setImeOff(true);
        b4.sent.clear();
        o4.text("a");
        eq("[1:0000910000000000, 1:0000000000000000, 1:0000040000000000, 1:0000000000000000]", b4.sent.toString(), "IME を切ってから a");
        b4.sent.clear();
        o4.setCtrl(Out.CTRL_ONCE);
        o4.text("c");
        ok(!b4.sent.toString().contains("91"), "Ctrl＋c の時は IME のキーを挟まない（" + b4.sent + "）");
        // USB・Wi-Fi はサーバーが paste を言えば貼る（日本語入力に化けない・改行もそのまま）・修飾の最中は text
        pasteOn = true;
        modsOn = true;
        Out o5 = new Out(u, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o5.setRoute(Out.Route.USB);
        u.sent.clear();
        o5.text("あ");
        eq("[" + io.github.kobaaiapps.waai.core.Proto.text("あ") + "]", u.sent.toString(), "⚙ で選ばなければ貼らない（既定は1字ずつ・査読 1.11）");
        o5.setPaste(true);
        u.sent.clear();
        o5.text("あ\nb");
        eq("[" + io.github.kobaaiapps.waai.core.Proto.paste("あ\nb") + "]", u.sent.toString(), "貼る");
        // 以前のサーバー（mod だけ・shift を言わない）には Shift を送らない（送ると断られて切れる）
        shiftOn = false;
        eq(Out.Res.DOWN, o5.setShift(Out.CTRL_ONCE), "1.10 の受け口では Shift を使えない");
        eq(Out.Res.OK, o5.setCtrl(Out.CTRL_OFF), "Ctrl はそのまま");
        shiftOn = true;
        u.sent.clear();
        o5.setShift(Out.CTRL_ONCE);
        o5.text("b");
        eq("[mod shift 1, " + io.github.kobaaiapps.waai.core.Proto.text("b") + ", mod shift 0]", u.sent.toString(), "Shift の最中は text");
        pasteOn = false;
        u.sent.clear();
        o5.text("b");
        eq("[" + io.github.kobaaiapps.waai.core.Proto.text("b") + "]", u.sent.toString(), "古い受け口は text");
        ok(io.github.kobaaiapps.waai.core.Proto.paste("x").startsWith("paste ") && io.github.kobaaiapps.waai.core.Proto.paste("") == null, "paste の形（空は送らない）");
        // caps の読み
        eq("[wheelf, mod, paste]", io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf mod paste " + "0".repeat(64)).toString(), "1.11 の caps");
        eq("[wheelf, mod]", io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf mod " + "0".repeat(64)).toString(), "caps の中身");
    }

    static boolean modsOn;
    static int connNo;
    static boolean pasteOn, shiftOn;

    /** 1.9: SDP の記録の大きさ（AOSP の HID_DevAddRecord と同じ順で数える・Sdp.java の注）。 */
    static void sdp() {
        // Android 15 までは形の長さを1バイトで書く＝251 バイトまで。マウスの形はどの版でも入り、タッチパッド付きは 16 から
        ok(io.github.kobaaiapps.waai.core.Sdp.fits(33, Hid.DESCRIPTOR.length), "Android 13 でマウスの形（" + Hid.DESCRIPTOR.length + "）は入る");
        ok(!io.github.kobaaiapps.waai.core.Sdp.fits(33, Hid.DESCRIPTOR_PTP.length), "Android 13 ではタッチパッド付きの形は登録しない（ZenFone 5）");
        ok(!io.github.kobaaiapps.waai.core.Sdp.fits(35, Hid.DESCRIPTOR_PTP.length), "Android 15 でも");
        ok(io.github.kobaaiapps.waai.core.Sdp.fits(36, Hid.DESCRIPTOR_PTP.length), "Android 16 は入る（X7 で通った）");
        ok(io.github.kobaaiapps.waai.core.Sdp.fits(33, 251) && !io.github.kobaaiapps.waai.core.Sdp.fits(33, 252), "境目は 251（4＋長さが 255 に収まる）");
        int mouse = io.github.kobaaiapps.waai.core.Sdp.room(io.github.kobaaiapps.waai.core.Sdp.NAME, io.github.kobaaiapps.waai.core.Sdp.DESCRIPTION,
                io.github.kobaaiapps.waai.core.Sdp.PROVIDER, Hid.DESCRIPTOR.length);
        int ptpRoom = io.github.kobaaiapps.waai.core.Sdp.room(io.github.kobaaiapps.waai.core.Sdp.NAME, io.github.kobaaiapps.waai.core.Sdp.DESCRIPTION,
                io.github.kobaaiapps.waai.core.Sdp.PROVIDER, Hid.DESCRIPTOR_PTP.length);
        ok(mouse >= 60, "マウスの形は 600 から 60 バイト以上の余り（" + mouse + "）");
        ok(ptpRoom >= 60, "タッチパッド付きの形も 600 から 60 バイト以上の余り（" + ptpRoom + "・形 " + Hid.DESCRIPTOR_PTP.length + " バイト）");
        // 以前の実機で入らなかった形（1.7・1.8 の 539 バイト＋「PC のマウスとキー」）は、この数えでも入らない＝数え方が実機と合う
        ok(io.github.kobaaiapps.waai.core.Sdp.room("手元", "PC のマウスとキー", "sample", 539) <= 0, "1.8 のタッチパッド付きの形は入らない（実機の failed to complete SDP record と同じ）");
        ok(io.github.kobaaiapps.waai.core.Sdp.room("手元", "PC のマウスとキー", "sample", 200) > 0, "1.8 のマウスの形は入る（実機でマウスは動いた）");
        eq(6, "手元".getBytes(java.nio.charset.StandardCharsets.UTF_8).length, "名前は「手元」のまま（UTF-8 で 6）");
        // 詰めた形でも指の集まりと中身は同じ（指 3 本・Contact ID 3 つ・X/Y 6 つ・Confidence/Tip）
        byte[] d = Ptp.collections();
        eq(4, count(d, new int[]{0x09, 0x22, 0xA1, 0x02}), "指の括り 3 つ＋設定の集まりの Input Mode の括り 1 つ（資料の見本と同じ）");
        eq(3, count(d, new int[]{0x09, 0x51, 0x81, 0x02}), "Contact ID 3 つ");
        eq(3, count(d, new int[]{0x09, 0x30, 0x81, 0x02}), "X 3 つ");
        eq(3, count(d, new int[]{0x09, 0x31, 0x81, 0x02}), "Y 3 つ");
        eq(3, count(d, new int[]{0x09, 0x47, 0x09, 0x42}), "Confidence・Tip 3 つ");
        eq(1, count(d, new int[]{0x65, 0x11}), "単位（cm）は1回だけ書く（2本目からは前のまま）");
    }

    static int count(byte[] hay, int[] needle) {
        int c = 0;
        outer:
        for (int i = 0; i + needle.length <= hay.length; i++) {
            for (int j = 0; j < needle.length; j++) if ((hay[i + j] & 0xFF) != needle[j]) continue outer;
            c++;
        }
        return c;
    }

    /** 報告の形を読んで、{種類(0 入力・1 出力・2 Feature), 印} ごとのビット数を数える（試験用の小さな読み手）。 */
    static java.util.Map<String, Integer> bits(byte[] d) {
        java.util.Map<String, Integer> m = new java.util.TreeMap<>();
        int size = 0, count = 0, id = 0, depth = 0;
        for (int i = 0; i < d.length; ) {
            int b = d[i] & 0xFF;
            int n = b & 3;
            if (n == 3) n = 4;
            int type = (b >> 2) & 3, tag = b >> 4;
            long v = 0;
            for (int k = 0; k < n; k++) v |= (long) (d[i + 1 + k] & 0xFF) << (8 * k);
            if (type == 1 && tag == 7) size = (int) v;
            if (type == 1 && tag == 9) count = (int) v;
            if (type == 1 && tag == 8) id = (int) v;
            if (type == 0) {
                String k = tag == 8 ? "in" : tag == 9 ? "out" : tag == 11 ? "feat" : null;
                if (k != null) m.merge(k + id, size * count, Integer::sum);
                if (tag == 10) depth++;
                if (tag == 12) depth--;
            }
            i += 1 + n;
        }
        m.put("depth", depth);
        return m;
    }

    /** 1.7: Windows の高精度タッチパッド（PTP）。 */
    static void ptp() {
        java.util.Map<String, Integer> m = bits(Hid.DESCRIPTOR_PTP);
        eq(0, (int) m.get("depth"), "括りの開きと閉じが合う");
        eq(Ptp.LEN * 8, (int) m.get("in" + Ptp.ID_INPUT), "タッチパッドの入力の長さ（" + Ptp.LEN + " バイト）");
        eq(8, (int) m.get("feat" + Ptp.ID_CAPS), "指の数・板の種類＝1 バイト");
        eq(256 * 8, (int) m.get("feat" + Ptp.ID_HQA), "認証の塊＝256 バイト");
        eq(8, (int) m.get("feat" + Ptp.ID_MODE), "Input Mode＝1 バイト");
        eq(8, (int) m.get("feat" + Ptp.ID_SWITCH), "Surface・Button switch＝1 バイト");
        eq(Hid.MOUSE_LEN * 8, (int) m.get("in" + Hid.MOUSE), "マウスの入力は 5 バイトのまま");
        eq(Hid.KB_LEN * 8, (int) m.get("in" + Hid.KEYBOARD), "キーボードの入力は 8 バイトのまま");
        eq(Hid.MOUSE_LEN * 8, (int) bits(Hid.DESCRIPTOR).get("in" + Hid.MOUSE), "PTP を切った形はマウス 5 バイト");
        ok(!bits(Hid.DESCRIPTOR).containsKey("in" + Ptp.ID_INPUT), "PTP を切った形にタッチパッドは無い");
        eq(256, Ptp.HQA.length, "資料の見本の塊は 256 バイト");
        eq("fc28fe8440cb", hex(Arrays.copyOf(Ptp.HQA, 6)), "塊の頭");
        eq("e524c2", hex(Arrays.copyOfRange(Ptp.HQA, 253, 256)), "塊の尻");
        ok(contains(Hid.DESCRIPTOR_PTP, new int[]{0x05, 0x0D, 0x09, 0x05, 0xA1, 0x01}), "Digitizers / Touch Pad の集まり");
        ok(contains(Hid.DESCRIPTOR_PTP, new int[]{0x05, 0x0D, 0x09, 0x0E, 0xA1, 0x01}), "Configuration の集まり");
        // Feature の返事と書き込み
        Ptp p = new Ptp();
        eq("03", hex(p.feature(Ptp.ID_CAPS)), "指は最大 3・板の種類 0");
        ok(Hid.DESCRIPTOR_PTP.length < 600, "報告の形は 600 バイト未満（" + Hid.DESCRIPTOR_PTP.length + "・Android の案内に載る見込みの大きさ）");
        eq(256, p.feature(Ptp.ID_HQA).length, "塊の返事");
        eq(null, p.feature(9), "知らない印");
        ok(!p.ptpMode(), "書かれる前はマウス");
        ok(p.setFeature(Ptp.ID_MODE, new byte[]{3}), "Input Mode 3 を受ける");
        ok(p.ptpMode(), "3＝タッチパッド");
        ok(p.setFeature(Ptp.ID_MODE, new byte[]{(byte) Ptp.ID_MODE, 0}), "印付きの形も読む");
        ok(!p.ptpMode(), "0＝マウスに戻る");
        ok(!p.setFeature(Ptp.ID_MODE, new byte[]{11}), "範囲の外は断る");
        p.setFeature(Ptp.ID_MODE, new byte[]{3});
        // 指: そのまま流す・離れた指は1回だけ Tip 0・6 本目は抑える
        eq(null, p.frame(0), "指が無ければ送らない");
        p.update(new int[][]{{10, 100, 200}, {11, 3300, 50}});
        byte[] f = p.frame(1);
        eq(Ptp.LEN, f.length, "報告の長さ");
        eq("036400c800", hex(Arrays.copyOfRange(f, 0, 5)), "1本目: Confidence・Tip・ID 0・X 100・Y 200");
        eq("07800c3200", hex(Arrays.copyOfRange(f, 5, 10)), "2本目: ID 1・X は 3200 で止める・Y 50");
        eq(2, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2],"Contact Count 2");
        eq("0a00", hex(Arrays.copyOfRange(f, Ptp.MAX * Ptp.FINGER_LEN, Ptp.MAX * Ptp.FINGER_LEN + 2)), "Scan Time＝1ms＝10（100µs）");
        p.update(new int[][]{{11, 3000, 60}});   // 1本目が離れた
        f = p.frame(2);
        eq("016400c800", hex(Arrays.copyOfRange(f, 0, 5)), "離れた指は Tip 0 で最後の位置");
        eq(2, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2],"離れる回も数に入る");
        f = p.frame(3);
        eq("07b80b3c00", hex(Arrays.copyOfRange(f, 0, 5)), "次の回は残りの指だけ（ID 1 のまま）");
        eq(1, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2],"1本");
        p.update(new int[][]{{11, 3000, 60}, {20, 1, 1}, {21, 2, 2}, {24, 5, 5}});
        f = p.frame(4);
        eq(3, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2], "3本まで（4本目は抑える）");
        p.update(new int[][]{{24, 5, 5}});   // 抑えた指は、ほかが離れても離れるまで送らない
        p.frame(5);
        f = p.frame(6);
        eq(0, f == null ? 0 : (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2], "抑えた指は送らない");
        p.clear();
        p.frame(7);
        ok(!p.active(), "全部離した");
        p.setFeature(Ptp.ID_SWITCH, new byte[]{2});   // Surface を切った
        p.update(new int[][]{{30, 10, 10}});
        eq("01", hex(Arrays.copyOfRange(p.frame(8), 0, 1)), "Surface switch 0 なら Tip を立てない");
        p.forget();
        ok(!p.ptpMode() && !p.active(), "つなぎ直したらマウスに戻り、指も忘れる");
        // 1: 離した指を同じ番号ですぐ置き直しても、前の指の Tip 0 は届き、新しい指は別の ID
        Ptp r = new Ptp();
        r.update(new int[][]{{0, 100, 100}});
        r.frame(0);
        r.update(new int[0][]);
        r.update(new int[][]{{0, 2000, 2000}});
        f = r.frame(8);
        eq(2, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2], "前の指（離す）と新しい指の 2つ");
        eq("0164006400", hex(Arrays.copyOfRange(f, 0, 5)), "ID 0 は Tip 0 で最後の位置");
        eq("07d007d007", hex(Arrays.copyOfRange(f, 5, 10)), "新しい指は ID 1 で 2000,2000");
        f = r.frame(16);
        eq(1, (int) f[Ptp.MAX * Ptp.FINGER_LEN + 2], "次は新しい指だけ");
        eq(20, Ptp.toLogical(10f, 10f), "1mm＝20（0.05mm 刻み）");

        // Out: Windows が Input Mode 3 を書いた時だけ、パネルの指を ID 3 で送る・道が変わる時は離す
        FakeBt b = new FakeBt();
        Out o = new Out(new FakeTcp(), new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        Ptp q = new Ptp();
        o.setRoute(Out.Route.BT);
        o.setPtp(q, true);
        ok(!o.ptpActive(), "Input Mode を書かれる前は使わない（マウス）");
        eq(Out.Res.DOWN, o.touches(new int[][]{{1, 10, 10}}), "使わない時は受けない");
        q.setFeature(Ptp.ID_MODE, new byte[]{3});
        ok(o.ptpActive(), "書かれたら使う");
        b.sent.clear();
        eq(Out.Res.OK, o.touches(new int[][]{{1, 10, 10}}), "指を受ける");
        eq(1, o.flushBt(), "1つ送る");
        ok(b.sent.get(0).startsWith(Ptp.ID_INPUT + ":03"), "印 3・Tip（" + b.sent + "）");
        b.sent.clear();
        o.releaseAll();
        ok(b.sent.toString().contains(Ptp.ID_INPUT + ":01"), "全部離すでタッチパッドの指も Tip 0 で送る（" + b.sent + "）");
        o.setPtp(q, false);
        ok(!o.ptpActive(), "⚙ で切れば使わない");
        o.setPtp(q, true);
        o.setEditing(true);
        ok(!o.ptpActive(), "並べ替えの間は使わない");
        o.setEditing(false);
        o.setRoute(Out.Route.USB);
        ok(!o.ptpActive(), "USB では使わない");
        // タッチパッドの指の離れを取りこぼしても、30 秒で Tip 0 を送って離す
        final long[] t2 = {0};
        FakeBt b2 = new FakeBt();
        Out o2 = new Out(new FakeTcp(), new FakeTcp(), b2, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return t2[0];
            }
        });
        Ptp q2 = new Ptp();
        q2.setFeature(Ptp.ID_MODE, new byte[]{3});
        o2.setRoute(Out.Route.BT);
        o2.setPtp(q2, true);
        o2.touches(new int[][]{{1, 10, 10}});
        o2.flushBt();
        t2[0] += Out.TOUCH_MAX_MS + 1;
        b2.sent.clear();
        o2.flushBt();
        ok(b2.sent.toString().contains(Ptp.ID_INPUT + ":01"), "30 秒何も来なければ Tip 0（" + b2.sent + "）");
        ok(!q2.active(), "指を空けた");
        o2.touches(new int[][]{{1, 10, 10}});
        o2.lost();
        ok(!q2.active(), "切れたら指を空ける");
        // 3: 指を止めたまま（叩いて引く途中で考えている）でも、見回りが来る間は Tip 0 にしない
        o2.setRoute(Out.Route.USB);
        o2.setRoute(Out.Route.BT);
        int[][] still = {{1, 10, 10}};
        o2.touches(still);
        o2.flushBt();
        for (int i = 0; i < 40; i++) {
            t2[0] += 1000;
            o2.stillTouching(still);
        }
        b2.sent.clear();
        o2.flushBt();
        ok(b2.sent.toString().contains(Ptp.ID_INPUT + ":03"), "40 秒止めていても Tip 1 のまま（" + b2.sent + "）");
    }

    /** 1.6: スクロールの加速（ゆっくりは 1.5 のまま・速いほど多く・上限で止まる・切なら 1 倍）。 */
    static void accel() {
        io.github.kobaaiapps.waai.core.Touch.ScrollAccel a = new io.github.kobaaiapps.waai.core.Touch.ScrollAccel();
        eq(1f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(0.2f, 2), "閾値より遅ければ 1 倍");
        eq(1f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(0.4f, 2), "閾値ちょうどは 1 倍");
        eq(2f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(0.9f, 2), "ふつう: 0.5 dp/ms 超えて 1+2×0.5＝2 倍");
        eq(3.5f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(10f, 2), "ふつうの上限 3.5");
        eq(2f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(10f, 1), "弱の上限 2");
        eq(6f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(10f, 3), "強の上限 6");
        eq(1f, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(10f, 0), "切は 1 倍");
        ok(io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(1f, 3) > io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(1f, 2)
                && io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(1f, 2) > io.github.kobaaiapps.waai.core.Touch.ScrollAccel.curve(1f, 1), "強＞ふつう＞弱");
        eq(2, io.github.kobaaiapps.waai.core.Touch.ScrollAccel.clampLevel(9), "知らない段はふつう");
        // 速さのならし: 8ms ごとに 1dp（0.125 dp/ms）＝ゆっくり＝1 倍のまま
        a.reset();
        float g = 0;
        for (int i = 0; i < 20; i++) g = a.gain(i * 8, 1f);
        eq(1f, g, "ゆっくりは 1 倍");
        // 8ms ごとに 16dp（2 dp/ms）＝速い＝上限まで
        a.reset();
        for (int i = 0; i < 40; i++) g = a.gain(i * 8, 16f);
        eq(3.5f, g, "速いと上限");
        // 2本の指が同じ時刻に別々に来ても足し合わせて測る（本数で割った分の速さを半分に見ない）
        a.reset();
        for (int i = 0; i < 40; i++) {
            a.gain(i * 8, 4f);
            g = a.gain(i * 8, 4f);
        }
        ok(Math.abs(a.speed() - 1.0f) < 0.05f, "同じ時刻の 4dp＋4dp＝8dp/8ms＝1 dp/ms（" + a.speed() + "）");
        // 3: 速く払ってから指を止め、動き出した1回目に止まる前の速さを持ち込まない
        a.reset();
        for (int i = 0; i < 40; i++) a.gain(i * 8, 16f);
        eq(1f, a.gain(40 * 8 + 300, 1f), "300ms 止めた後の動き出しは 1 倍");
        // Gesture に付けると、速い2本指は多く・遅い2本指は 1.5 と同じ量
        int slow = scrollSum(2, 1f), slowNo = scrollSum(0, 1f);
        eq(slowNo, slow, "ゆっくりは加速なしと同じ量（1.5 のまま）");
        int fast = scrollSum(2, 16f), fastNo = scrollSum(0, 16f);
        ok(fast > fastNo * 2, "速いと 2 倍より多い（" + fast + " / " + fastNo + "）");
    }

    /** 2本指で 30 回・1回 step 方向に d dp（8ms ごと）動かした縦の合計（unit 120・pxPerDp 1・step 36）。 */
    static int scrollSum(int level, float d) {
        final int[] sum = {0};
        io.github.kobaaiapps.waai.core.Gesture g = new io.github.kobaaiapps.waai.core.Gesture(new io.github.kobaaiapps.waai.core.Gesture.Sink() {
            public void move(int dx, int dy) {}
            public void click(char c) {}
            public void down() {}
            public void up() {}
            public void scroll(int v, int h) {
                sum[0] += v;
            }
        });
        g.unit = Out.FINE;
        g.step = 36;
        if (level > 0) {
            g.accel = new io.github.kobaaiapps.waai.core.Touch.ScrollAccel();
            g.accel.level = level;
        }
        g.down(0, 0, 100, 100);
        g.down(0, 1, 200, 100);
        float y = 100;
        for (int i = 1; i <= 30; i++) {
            y += d;
            g.move(i * 8, 0, 100, y);
            g.move(i * 8, 1, 200, y);
        }
        return sum[0];
    }

    /** 1.5: 2本指のスクロールを細かい量（1/120 段）で。 */
    static void fine() {
        // USB: サーバーが caps wheelf を言えば wheelf でそのまま
        FakeTcp u = new FakeTcp() {
            public boolean fine() {
                return fineOn;
            }
        };
        Out o = new Out(u, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.USB);
        fineOn = true;
        u.sent.clear();
        o.scrollFine(37, -15);
        eq("[wheelf 37, hwheelf -15]", u.sent.toString(), "細かい量のまま");
        u.sent.clear();
        o.scrollFine(5000, 0);
        eq("[wheelf 5000]", u.sent.toString(), "1.8（監査 A-3）: 2400 を超えても捨てない（Link が 2400 ずつ分ける＝下の Link の試験）");
        // 古いサーバー（caps なし）＝溜めて 120 ごとに段の wheel（互換）
        fineOn = false;
        u.sent.clear();
        o.scrollFine(100, 0);
        eq("[]", u.sent.toString(), "120 に満たなければまだ送らない");
        o.scrollFine(30, 0);
        eq("[wheel 1]", u.sent.toString(), "130＝1段＋端数 10 を持ち越す");
        u.sent.clear();
        o.scrollFine(110, 0);
        eq("[wheel 1]", u.sent.toString(), "端数 10＋110＝1段");
        u.sent.clear();
        o.scrollFine(-60, 0);
        o.scrollFine(-60, 0);
        eq("[wheel -1]", u.sent.toString(), "逆向きも");
        // 1: 古いサーバーで 1回 20 段を超えた分の持ち越しは 20 段まで（際限なく溜めない）・逆向きは前の残りを捨てる
        u.sent.clear();
        o.scrollFine(120 * 45, 0);
        eq("[wheel 20]", u.sent.toString(), "1回は 20 段まで");
        u.sent.clear();
        o.scrollFine(-120, 0);
        eq("[wheel -1]", u.sent.toString(), "逆向きはすぐ逆へ（溜めた残りに食われない）");
        u.sent.clear();
        o.scrollFine(120 * 45, 0);
        o.scrollFine(1, 0);
        o.scrollFine(1, 0);
        o.scrollFine(1, 0);
        eq("[wheel 20, wheel 20]", u.sent.toString(), "持ち越しは 20 段まで（45-20＝25 のうち 20 だけ残る）");
        // Bluetooth: Windows が倍率を書くまでは段・書いたら 1単位＝15/120 段
        final int[] feat = {0};
        FakeBt b = new FakeBt() {
            public int[] mult() {
                return Hid.multipliers(feat[0]);
            }
        };
        Out ob = new Out(new FakeTcp(), new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        ob.setRoute(Out.Route.BT);
        b.sent.clear();
        ob.scrollFine(60, 0);
        eq(0, ob.flushBt(), "倍率なし: 半段はまだ送らない");
        ob.scrollFine(60, 0);
        ob.flushBt();
        eq("[2:0000000100]", b.sent.toString(), "倍率なし: 1段");
        feat[0] = 0x05;   // Windows が縦横とも 1 を書いた
        b.sent.clear();
        ob.scrollFine(45, -30);
        ob.flushBt();
        eq("[2:00000003fe]", b.sent.toString(), "倍率 8: 45/15＝3・-30/15＝-2");
        b.sent.clear();
        ob.scrollFine(10, 0);
        eq(0, ob.flushBt(), "15 に満たない端数は持ち越す");
        ob.scrollFine(5, 0);
        ob.flushBt();
        eq("[2:0000000100]", b.sent.toString(), "10＋5＝1単位");
        // 1: 倍率 8 の時も ▲▼（wheel 段）は1段＝8 単位
        b.sent.clear();
        ob.wheel(3);
        ob.hwheel(-1);
        ob.flushBt();
        eq("[2:00000018f8]", b.sent.toString(), "3段＝24・-1段＝-8");
        // 4: 向きが変わったら前の端数を捨てる（倍率 1 の時・古いサーバーも同じ）
        feat[0] = 0;
        b.sent.clear();
        ob.scrollFine(220, 0);   // 1段＋端数 100
        ob.flushBt();
        eq("[2:0000000100]", b.sent.toString(), "1段");
        b.sent.clear();
        ob.scrollFine(-130, 0);  // 逆向き 130：前の端数 +100 を捨てるので1段出る（捨てなければ -30 で何も出ない）
        ob.flushBt();
        eq("[2:000000ff00]", b.sent.toString(), "逆向きの最初の1段が出る");
        // 5: Link は細かいホイールを動きと同じ入れ物で足し合わせる（詰まっても行が溜まらない）
        io.github.kobaaiapps.waai.core.Link lk = new io.github.kobaaiapps.waai.core.Link("127.0.0.1", 1, null, null);
        lk.upForTest();
        lk.wheelFine(10, 0);
        lk.wheelFine(15, -3);
        lk.move(2, 2);
        lk.send("click l");
        lk.wheelFine(5, 0);
        eq("[wheelf 25, hwheelf -3, move 2 2, click l, wheelf 5]", lk.drainForTest().toString(), "続いたスクロールは足し合わせ・動きとの順と命令の前後は保つ（1.8 監査 A-4）");
        lk.move(1, 0);
        lk.wheelFine(30, 0);
        lk.move(5, 0);
        eq("[move 1 0, wheelf 30, move 5 0]", lk.drainForTest().toString(), "動く→スクロール→動くの順のまま（別の窓をスクロールしない）");
        lk.wheelFine(5000, 0);
        eq("[wheelf 2400, wheelf 2400, wheelf 200]", lk.drainForTest().toString(), "大きい量は 2400 ずつ");
        // HID の作り: Feature の読み方
        eq("1,1", join(Hid.multipliers(0)), "書いていない＝倍率 1");
        eq("8,1", join(Hid.multipliers(1)), "縦だけ");
        eq("8,8", join(Hid.multipliers(5)), "縦横");
        eq(5, Hid.featureFrom(new byte[]{5}), "印なし");
        eq(5, Hid.featureFrom(new byte[]{Hid.MOUSE, 5}), "印付き");
        eq(-1, Hid.featureFrom(new byte[]{3}), "2 ビットに 3＝範囲の外");
        eq(-1, Hid.featureFrom(new byte[0]), "空");
        eq(1, Hid.featureFrom(new byte[]{1, 7}), "頭が印でなければ頭を読む");
        ok(contains(Hid.DESCRIPTOR, new int[]{0x09, 0x48, 0x15, 0x00, 0x25, 0x01, 0x35, 0x01, 0x45, Hid.MULT, 0x75, 0x02, 0x95, 0x01, 0xB1, 0x02}),
                "Resolution Multiplier（Feature・論理 0〜1・物理 1〜8）");
        // 指の動き: unit=120 なら step px で 120（速さは同じ）
        final List<String> got = new ArrayList<>();
        io.github.kobaaiapps.waai.core.Gesture g = new io.github.kobaaiapps.waai.core.Gesture(new io.github.kobaaiapps.waai.core.Gesture.Sink() {
            public void move(int dx, int dy) {}
            public void click(char c) {}
            public void down() {}
            public void up() {}
            public void scroll(int v, int h) {
                got.add(v + "," + h);
            }
        });
        g.unit = Out.FINE;
        g.step = 60;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.move(20, 0, 100, 160);
        g.move(20, 1, 200, 160);
        int sum = 0;
        for (String s : got) sum += Integer.parseInt(s.split(",")[0]);
        eq(120, sum, "2本で 60px＝120（1段）を細かく");
        ok(got.size() >= 2, "1段を細かく分けて出す（" + got + "）");
        // caps の行を読む
        eq("[wheelf]", io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf " + "0".repeat(64)).toString(), "caps の中身");
    }

    static boolean fineOn;

    static String join(int[] a) {
        return a[0] + "," + a[1];
    }

    static boolean contains(byte[] hay, int[] needle) {
        outer:
        for (int i = 0; i + needle.length <= hay.length; i++) {
            for (int j = 0; j < needle.length; j++) if ((hay[i + j] & 0xFF) != needle[j]) continue outer;
            return true;
        }
        return false;
    }

    /** 1.4: 指を置いている間は空の報告で起こしておく・間隔・詰まりの数え・詰まった後にまとめる。 */
    static void awake() {
        final long[] now = {1000}, ns = {0};
        final SlowBt b = new SlowBt(ns);
        Out o = new Out(new FakeTcp(), new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return now[0];
            }
        });
        o.setNanos(new Out.Nanos() {
            public long now() {
                return ns[0];
            }
        });
        o.setRoute(Out.Route.BT);
        b.sent.clear();
        eq(0, o.flushBt(), "指が乗っていなければ空の報告は送らない");
        o.touch(true);
        eq(1, o.flushBt(), "指が乗っている間は動きが無くても送る");
        eq("[2:0000000000]", b.sent.toString(), "動き 0 の報告");
        o.move(3, 0);
        b.sent.clear();
        o.flushBt();
        eq("[2:0003000000]", b.sent.toString(), "動きがあればそれを送る（空の報告は足さない）");
        o.touch(false);
        b.sent.clear();
        now[0] += 500;
        eq(1, o.flushBt(), "離して 1 秒までは続ける");
        now[0] += 600;
        eq(0, o.flushBt(), "1 秒を過ぎたら止める");
        o.touch(true);
        o.setKeepAwake(false);
        eq(0, o.flushBt(), "切なら送らない");
        o.setKeepAwake(true);
        o.setEditing(true);
        eq(0, o.flushBt(), "並べ替えの間は送らない");
        o.setEditing(false);
        o.setRoute(Out.Route.USB);
        eq(0, o.flushBt(), "USB の道では送らない");
        o.setRoute(Out.Route.BT);
        eq(0, o.flushBt(), "1.8: 道を替えたら指の印は下ろす（空の報告を続けない）");
        o.touch(true);
        o.down();
        b.sent.clear();
        o.flushBt();
        eq("[2:0100000000]", b.sent.toString(), "押したままの間の空の報告はボタンを付けて（離れない）");
        o.up();
        o.touch(false);
        now[0] += 5000;
        // 間隔
        o.setPeriod(4);
        eq(4L, o.period(), "4ms");
        o.setPeriod(16);
        eq(16L, o.period(), "16ms");
        o.setPeriod(5);
        eq(8L, o.period(), "知らない値は 8ms");
        // 詰まりの数え（sendReport が 30ms 以上）
        o.move(1, 0);
        b.cost = 45L * 1000000L;
        o.flushBt();
        b.cost = 1000000L;
        o.move(1, 0);
        o.flushBt();
        long[] s = o.stalls();
        eq(1L, s[0], "詰まりは1回");
        eq(1L, s[1], "直近1分にも1回");
        eq(45L, s[2], "最長 45ms");
        now[0] += 61000;
        eq(0L, o.stalls()[1], "1分たてば直近からは外れる");
        // 詰まっている間に溜まった動きは、次の回に（各軸 127 まで・2つまで）まとめて出す＝列を長くしない
        b.sent.clear();
        for (int i = 0; i < 100; i++) o.move(5, 0);   // 500 たまる
        eq(2, o.flushBt(), "2つまで");
        eq(2, o.flushBt(), "次も2つまで");
        eq(0, o.flushBt(), "もう無い");
        eq("[2:007f000000, 2:007f000000, 2:007f000000, 2:0077000000]", b.sent.toString(), "500＝127×3＋119（捨てない）");
        // 指の離れを取りこぼしても空の報告が止まらなくならない
        o.setPeriod(8);
        while (o.flushBt() > 0) { }
        o.touch(true);
        eq(1, o.flushBt(), "指が乗っている間は空の報告");
        now[0] += Out.TOUCH_MAX_MS + 1;
        eq(0, o.flushBt(), "30 秒を超えたら（離れを取りこぼしても）止める");
        o.touch(true);
        o.releaseAll();
        eq(0, o.flushBt(), "全部離すで指の印も下ろす");
        o.touch(true);
        o.lost();
        eq(0, o.flushBt(), "切れたら指の印も下ろす");
        // 3: 指を止めたまま乗せていても、画面の見回り（stillTouching）が来る間は 30 秒で切らない
        o.touch(true);
        for (int i = 0; i < 40; i++) {
            now[0] += 1000;
            o.stillTouching(null);
        }
        eq(1, o.flushBt(), "40 秒止めていても見回りが来ていれば起こしておく");
        o.touch(false);
        now[0] += 5000;
        // 上限は間隔に比例（16ms なら4つ＝秒あたり同じ量まで出せる・離した後に滑らない）
        o.setPeriod(16);
        b.sent.clear();
        for (int i = 0; i < 100; i++) o.move(5, 0);
        eq(4, o.flushBt(), "16ms は4つまで");
        o.setPeriod(4);
        for (int i = 0; i < 100; i++) o.move(5, 0);
        o.flushBt();
        o.setPeriod(8);
        while (o.flushBt() > 0) { }
        // 「送った数」に空の報告は入れない
        long s0 = o.stats()[0];
        o.touch(true);
        o.flushBt();
        o.flushBt();
        eq(s0, o.stats()[0], "空の報告は送った数に入れない");
        o.move(2, 0);
        o.flushBt();
        eq(s0 + 1, o.stats()[0], "動きの報告は入れる");
        o.touch(false);
    }

    /** 送りにかかる時間（ns）を差し替えられる FakeBt。 */
    static final class SlowBt extends FakeBt {
        final long[] ns;
        long cost;

        SlowBt(long[] ns) {
            this.ns = ns;
        }

        public boolean report(int id, byte[] data) {
            ns[0] += cost;
            return super.report(id, data);
        }
    }

    /** 1.3: Bluetooth の送り担当（まとめる・はみ出た分の持ち越し・ボタンの順番・数え）。 */
    static void pump() {
        FakeBt b = new FakeBt();
        FakeTcp u = new FakeTcp();
        Out o = new Out(u, new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.BT);
        b.sent.clear();
        // 指の動きが何回来ても、1回の間に送るのは1つ
        for (int i = 0; i < 10; i++) o.move(1, -2);
        o.wheel(1);
        o.hwheel(-1);
        eq(0, b.sent.size(), "ためるだけ");
        eq(1, o.flushBt(), "まとめて1つ");
        eq("[2:000aec01ff]", b.sent.toString(), "X=10・Y=-20・縦1・横-1 を1つの報告に");
        eq(0, o.flushBt(), "ためた物が無ければ送らない");
        // 溜まりが大きくても捨てずに全部・同じ回に
        b.sent.clear();
        o.move(300, -130);
        eq(2, o.flushBt(), "1回は2つまで（詰まった後に列を長くしない・1.4）");
        eq(1, o.flushBt(), "残りは次の回");
        eq("[2:007f810000, 2:007ffd0000, 2:002e000000]", b.sent.toString(), "300＝127＋127＋46・-130＝-127＋-3（捨てない）");
        // 送り担当が錠の外で送っている間も、画面の move は待たない
        final Out[] ref = {null};
        final boolean[] moved = {false};
        FakeBt slow = new FakeBt() {
            public boolean report(int id, byte[] data) {
                if (ref[0] != null && !moved[0]) {
                    Thread t = new Thread(new Runnable() { public void run() { ref[0].move(1, 1); moved[0] = true; } });
                    t.start();
                    try {
                        t.join(2000);
                    } catch (InterruptedException ignored) {
                    }
                }
                return super.report(id, data);
            }
        };
        Out os = new Out(new FakeTcp(), new FakeTcp(), slow, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        os.setRoute(Out.Route.BT);
        os.move(5, 0);
        ref[0] = os;
        os.flushBt();
        ok(moved[0], "送っている最中に別の thread の move が通る（錠を持っていない）");
        ref[0] = null;
        slow.sent.clear();
        eq(1, os.flushBt(), "その間に来た動きは次の回");
        eq("[2:0001010000]", slow.sent.toString(), "次の回で出る");
        // 送り担当が送っている最中のクリックは、送りが終わるのを入口で待って後ろに並ぶ
        final java.util.concurrent.CountDownLatch inSend = new java.util.concurrent.CountDownLatch(1), go = new java.util.concurrent.CountDownLatch(1);
        final List<String> order = java.util.Collections.synchronizedList(new ArrayList<String>());
        FakeBt gate = new FakeBt() {
            public boolean report(int id, byte[] data) {
                if (data[1] == 9) {   // 動き（X=9）の送りで止まる
                    inSend.countDown();
                    try {
                        go.await();
                    } catch (InterruptedException ignored) {
                    }
                }
                order.add(hex(data));
                return true;
            }
        };
        final Out og = new Out(new FakeTcp(), new FakeTcp(), gate, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        og.setRoute(Out.Route.BT);
        order.clear();
        og.move(9, 0);
        Thread pumpT = new Thread(new Runnable() { public void run() { og.flushBt(); } });
        pumpT.start();
        try {
            inSend.await();
            Thread clicker = new Thread(new Runnable() { public void run() { og.click('l'); } });
            clicker.start();
            clicker.join(200);
            ok(clicker.isAlive(), "送りの最中のクリックは待つ");
            go.countDown();
            clicker.join(2000);
            pumpT.join(2000);
        } catch (InterruptedException e) {
            throw new AssertionError(e);
        }
        eq("[0009000000, 0100000000, 0000000000]", order.toString(), "動き→押す→離すの順");
        // ボタンは待たずにすぐ・その前にためた動きを全部出す（順番を崩さない）
        b.sent.clear();
        o.move(5, 0);
        o.move(200, 0);
        o.down();
        eq("[2:007f000000, 2:004e000000, 2:0100000000]", b.sent.toString(), "動き（205＝127＋78）を出してから押す");
        b.sent.clear();
        o.move(3, 3);
        o.flushBt();
        eq("[2:0103030000]", b.sent.toString(), "押したままの動きはボタンを付けて");
        b.sent.clear();
        o.move(-4, 0);
        o.up();
        eq("[2:01fc000000, 2:0000000000]", b.sent.toString(), "動きを出してから離す");
        b.sent.clear();
        o.move(7, 0);
        o.click('r');
        eq("[2:0007000000, 2:0200000000, 2:0000000000]", b.sent.toString(), "クリックの前に動き");
        // 離す・道が変わる・並べ替え・切れた時は、ためた動きを出さない（離した後に動かない）
        b.sent.clear();
        o.move(9, 9);
        o.releaseAll();
        eq(0, o.flushBt(), "全部離したらためた動きは捨てる");
        o.move(9, 9);
        o.lost();
        eq(0, o.flushBt(), "切れたらためた動きは捨てる");
        o.move(9, 9);
        o.setRoute(Out.Route.USB);
        o.setRoute(Out.Route.BT);
        eq(0, o.flushBt(), "道を変えたらためた動きは捨てる");
        o.move(9, 9);
        o.setEditing(true);
        eq(0, o.flushBt(), "並べ替えに入ったら捨てる");
        o.setEditing(false);
        // 数え（⚙ の「送った／断られた」）
        long[] s0 = o.stats();
        o.move(1, 0);
        b.up = false;   // ためた後に断られる（FakeBt は up=false の時 report が false）
        o.flushBt();
        long[] s1 = o.stats();
        eq(s0[1] + 1, s1[1], "断られた数");
        b.up = true;
        o.move(1, 0);
        o.flushBt();
        eq(s1[0] + 1, o.stats()[0], "送った数");
        // USB の道では今までどおりすぐ（Link が自分でまとめる）・送り担当は何もしない
        o.setRoute(Out.Route.USB);
        o.move(4, 4);
        eq(0, o.flushBt(), "USB では送り係は送らない");
        eq("move 4 4", u.sent.get(u.sent.size() - 1), "USB はすぐ Link.move");
    }

    // ---- 指の動き

    static final class Rec implements io.github.kobaaiapps.waai.core.Gesture.Sink {
        final List<String> ev = new ArrayList<>();
        int mx, my, sv, sh;
        float pz = 1;   // pinch の倍率の積

        public void pinch(float f) {
            pz *= f;
            if (ev.isEmpty() || !ev.get(ev.size() - 1).equals("pinch")) ev.add("pinch");
        }

        public void move(int dx, int dy) {
            mx += dx;
            my += dy;
            if (ev.isEmpty() || !ev.get(ev.size() - 1).equals("move")) ev.add("move");
        }

        public void click(char b) {
            ev.add("click " + b);
        }

        public void down() {
            ev.add("down");
        }

        public void up() {
            ev.add("up");
        }

        public void scroll(int v, int h) {
            sv += v;
            sh += h;
            if (ev.isEmpty() || !ev.get(ev.size() - 1).equals("scroll")) ev.add("scroll");
        }

        public void tap3() {
            ev.add("tap3");
        }
    }

    /** PC の住所の候補（知らせを読む・形の違う物を断る・試す順）。 */
    static void addrs() {
        if (noLan("addrs")) return;
        List<io.github.kobaaiapps.waai.core.Addrs.Cand> t = io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.41.25 ts=100.64.0.14");
        eq("[wifi=10.0.41.25, ts=100.64.0.14]", t.toString(), "知らせを読む");
        eq("[]", io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=8.8.8.8 ts=10.0.41.25 wifi=999.1.1.1 x=1.2.3.4 wifi=").toString(),
                "偽・形の違う住所は捨てる（公の住所・種類と合わない・壊れた形）");
        eq("[ts=100.64.0.1]", io.github.kobaaiapps.waai.core.Addrs.parse("addrs ts=100.64.0.1 ts=100.128.0.1").toString(), "Tailscale は 100.64.0.0/10 だけ");
        eq(4, io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.0.1 wifi=10.0.0.2 wifi=10.0.0.3 wifi=10.0.0.4 wifi=10.0.0.5").size(), "最大 4 つ");
        eq(t.toString(), io.github.kobaaiapps.waai.core.Addrs.load(io.github.kobaaiapps.waai.core.Addrs.save(t)).toString(), "覚えて読み直す");
        // 試す順: 同じ網 → ほかの網の住所 → Tailscale（VPN の網がある時だけ）・pair の時の住所も候補に
        // Tailscale のあるスマホは pair の時の網でない住所（もう一方の拠点）を Tailscale の後ろへ
        List<io.github.kobaaiapps.waai.core.Addrs.Cand> told = io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.41.77 ts=100.64.0.14");
        eq("[wifi=10.0.41.77, wifi=10.0.20.5]",
                io.github.kobaaiapps.waai.core.Addrs.order(told, "10.0.20.5", "10.0.41.22", true, false).toString(), "同じ網の住所が先・次にほかの網");
        eq("[wifi=10.0.41.77, ts=100.64.0.14, wifi=10.0.20.5]",
                io.github.kobaaiapps.waai.core.Addrs.order(told, "10.0.20.5", "10.0.41.22", true, true).toString(),
                "1.55: Tailscale のある電話: 電話の網 → Tailscale → PC が知らせた網でない pair の時の住所");
        eq("[wifi=10.0.20.5, wifi=10.0.41.77, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(told, "10.0.20.5", "10.0.20.9", true, true).toString(),
                "1.55: 電話の網に合う方が先・PC が知らせた今の住所は Tailscale より先");
        eq("[wifi=10.0.41.77, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(told, null, "10.0.41.22", true, true).toString(), "pair の網が分からない・網の住所が 1 つ");
        eq("[wifi=10.0.41.77, wifi=10.0.41.6, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(told, "10.0.41.6", "10.0.41.22", true, true).toString(),
                "再査読 軽E: Tailscale のある電話でも pair の網と同じ網の住所は Tailscale より先");
        List<io.github.kobaaiapps.waai.core.Addrs.Cand> two0 = io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.41.25 wifi=10.0.132.101 ts=100.64.0.14");
        eq("[wifi=10.0.132.101, wifi=10.0.41.25, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(two0, null, "10.0.132.30", true, true).toString(),
                "1.55: 電話と同じ網（家）の住所はいつも先頭・PC が知らせた最初の住所（工場）は Tailscale より先");
        eq("[ts=100.64.0.14]", io.github.kobaaiapps.waai.core.Addrs.order(told, "10.0.20.5", null, false, true).toString(), "Wi-Fi が無ければ Tailscale だけ（家・外）");
        eq("[]", io.github.kobaaiapps.waai.core.Addrs.order(told, null, null, false, false).toString(), "どちらも無ければ候補なし");
        eq("[wifi=10.0.41.25]", io.github.kobaaiapps.waai.core.Addrs.order(new ArrayList<io.github.kobaaiapps.waai.core.Addrs.Cand>(), "10.0.41.25", "10.0.41.22", true, false).toString(),
                "PC がまだ知らせていなければ pair の時の住所");
        // Link は署名の通った「addrs」の行だけ渡す（署名の無い・違う行は偽のサーバーとして切る）は peer() の Python のサーバーで試す
        // PC が複数の拠点の住所を知らせる＝スマホ（拠点）は拠点の住所が先・届かなければ家の住所（VPN 越し）・家のスマホは家の住所が先
        List<io.github.kobaaiapps.waai.core.Addrs.Cand> two = io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.41.25 wifi=10.0.132.101 ts=100.64.0.14");
        eq("[wifi=10.0.41.25, wifi=10.0.132.101]",
                io.github.kobaaiapps.waai.core.Addrs.order(two, "10.0.41.25", "10.0.41.55", true, false).toString(), "工場の電話: 工場 → 家（Tailscale 無し）");
        eq("[wifi=10.0.41.25, ts=100.64.0.14, wifi=10.0.132.101]",
                io.github.kobaaiapps.waai.core.Addrs.order(two, "10.0.41.25", "10.0.41.55", true, true).toString(),
                "工場の Tailscale のある電話: 工場 → Tailscale → 家（査読 重3）");
        eq("[wifi=10.0.132.101, wifi=10.0.41.25, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(two, "10.0.41.25", "10.0.132.30", true, true).toString(),
                "1.55: 家の Tailscale のある電話: 家の住所が先頭（前は Tailscale の後ろ＝工場の住所を 2 秒待ってから Tailscale）");
        // PC は家（今の住所 別の番号 を先に知らせる・拠点の 別の番号 も）・pair の時の住所は昔の拠点の 別の番号・スマホは家で Tailscale 入り
        List<io.github.kobaaiapps.waai.core.Addrs.Cand> f7 = io.github.kobaaiapps.waai.core.Addrs.parse("addrs wifi=10.0.132.101 wifi=10.0.41.19 ts=100.64.0.14");
        eq("[wifi=10.0.132.101, ts=100.64.0.14, wifi=10.0.41.19, wifi=10.0.41.25]",
                io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.132.57", true, true).toString(),
                "1.55: F7（家・Tailscale）: 家の住所 → Tailscale → 工場の古い住所（pair の時の住所を並びの元にしない）");
        eq("[wifi=10.0.41.19, wifi=10.0.41.25, wifi=10.0.132.101]",
                io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.41.22", true, false).toString(),
                "1.55: 工場の電話（Tailscale 無し）: 工場 → 家（並べて叩く＝Addrs.run）");
        eq("[wifi=10.0.41.19, wifi=10.0.41.25, wifi=10.0.132.101, ts=100.64.0.14]",
                io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.41.22", true, true).toString(),
                "1.55: 工場の Tailscale のある電話: 工場 → PC が知らせた今の住所（家）→ Tailscale");
        eq("[wifi=10.0.41.19, wifi=10.0.41.25, wifi=10.0.132.101]",
                io.github.kobaaiapps.waai.core.Addrs.run(io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.41.22", true, true), 0).toString(),
                "1.55: 並べて叩くのは Tailscale の前までの網の候補");
        eq("[wifi=10.0.132.101]",
                io.github.kobaaiapps.waai.core.Addrs.run(io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.132.57", true, true), 0).toString(),
                "1.55: Tailscale で切る（家の住所 1 つ＝並べない）");
        eq("[wifi=10.0.41.19, wifi=10.0.41.25]",
                io.github.kobaaiapps.waai.core.Addrs.run(io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.132.57", true, true), 2).toString(),
                "1.55: Tailscale の後ろの網の候補も一続きなら並べる");
        eq("[]", io.github.kobaaiapps.waai.core.Addrs.run(io.github.kobaaiapps.waai.core.Addrs.order(f7, "10.0.41.25", "10.0.132.57", true, true), 1).toString(),
                "1.55: Tailscale の番は並べない");
        eq(two.toString(), io.github.kobaaiapps.waai.core.Addrs.load(io.github.kobaaiapps.waai.core.Addrs.save(two)).toString(), "2 つの網の住所を覚えて読み直す");
        eq(true, io.github.kobaaiapps.waai.core.Addrs.hasNext(io.github.kobaaiapps.waai.core.Addrs.order(two, "10.0.41.25", "10.0.41.55", true, false),
                two.get(0)), "工場の住所に届かなければすぐ家の住所へ（1.34 の another）");
        eq(io.github.kobaaiapps.waai.core.Defaults.LAN_NAMES[0], io.github.kobaaiapps.waai.core.Addrs.place(two.get(0)), "置き場の名前: 工場");
        eq(io.github.kobaaiapps.waai.core.Defaults.LAN_NAMES[1], io.github.kobaaiapps.waai.core.Addrs.place(two.get(1)), "置き場の名前: 家");
        eq("Tailscale", io.github.kobaaiapps.waai.core.Addrs.place(two.get(2)), "置き場の名前: Tailscale");
        eq("網", io.github.kobaaiapps.waai.core.Addrs.place(new io.github.kobaaiapps.waai.core.Addrs.Cand("wifi", "10.0.0.5")), "置き場の名前: ほか");
    }

    /** 両手（遅れて着いた2本目＝叩く＝左・置いたまま＝押したまま・ほぼ同時の2本は今までどおり）。 */
    static void twoHand() {
        io.github.kobaaiapps.waai.core.Gesture g;
        Rec r;
        // なぞりながら、もう一方の指で叩く＝左クリック（すぐ出す・カーソルは動き続ける）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.move(100, 0, 140, 100);
        g.down(300, 1, 600, 300);   // 300ms 遅れて2本目
        g.move(320, 0, 160, 100);
        g.up(380, 1);               // 80ms で離した＝叩き
        g.move(400, 0, 180, 100);
        g.up(500, 0);
        g.tick(2000);
        eq("[move, click l, move]", r.ev.toString(), "叩く＝左（1本目を離しても叩きにしない）");
        eq(80, r.mx, "カーソルは2本目が乗っている間も動く");
        // 置いたまま＝押したまま（1本目のなぞりでドラッグ・2本目を離すと離す）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.down(400, 1, 600, 300);
        g.tick(750);                // TAP_MS を過ぎた（時間だけでは押さない）
        eq("[]", r.ev.toString(), "置いただけでは押さない");
        g.move(760, 0, 125, 100);
        eq("[]", r.ev.toString(), "1本目が少し動いた間は決めない（カーソルも待つ）");
        g.move(780, 0, 150, 100);   // 50px＞2×slop＝1本目だけがはっきり動いた＝押す
        g.move(800, 0, 200, 100);
        g.up(900, 1);
        g.up(950, 0);
        g.tick(2000);
        eq("[down, move, up]", r.ev.toString(), "置いたまま＋1本目のなぞり＝押したまま（ドラッグ）・離すと離す");
        eq(100, r.mx, "待っていた分も押した後に出す（押す所はずれない）");
        // 2本目を少し止めてから2本とも動かす＝スクロール（押したままにしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.step = 10;
        g.down(0, 0, 100, 100);
        g.down(300, 1, 300, 100);
        g.tick(700);
        for (int i = 1; i <= 6; i++) {
            g.move(700 + i * 10, 0, 100, 100 + i * 8);
            g.move(700 + i * 10, 1, 300, 100 + i * 8);
        }
        g.up(800, 1);
        g.up(810, 0);
        g.tick(2000);
        ok(!r.ev.contains("down") && r.ev.contains("scroll"), "止めてから2本で動かす＝スクロール（" + r.ev + "）");
        // 叩きが切なら置いたままでも押さない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.taps = false;
        g.down(0, 0, 100, 100);
        g.down(400, 1, 600, 300);
        g.move(800, 0, 200, 100);
        g.up(900, 1);
        g.up(950, 0);
        ok(!r.ev.contains("down"), "叩きが切なら押さない（" + r.ev + "）");
        // 1本目を先に離しても、押したままは2本目を離すまで
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.down(400, 1, 600, 300);
        g.move(800, 0, 200, 100);
        g.up(900, 0);
        eq("[down, move]", r.ev.toString(), "まだ押したまま");
        g.up(1000, 1);
        eq("[down, move, up]", r.ev.toString(), "2本目で離す");
        // 押していない時に1本目が離れた＝残った2本目では何もしない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.down(400, 1, 600, 300);
        g.up(500, 0);
        g.up(1500, 1);
        g.tick(3000);
        eq("[]", r.ev.toString(), "1本目が離れた後の2本目は何も出さない");
        // 端の帯の叩きの前の、まだ出していない叩きは出す
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(50, 0);
        g.down(150, 0, 10, 100);   // 帯を叩きに来た（2回目の叩きと見られる）
        g.flushPendingTap();
        g.cancel();
        eq("[click l]", r.ev.toString(), "前の叩きは出す・帯の叩きは捨てる");
        // ほぼ同時の2本＝今までどおり（2本で叩く＝右）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.down(60, 1, 300, 100);
        g.up(150, 1);
        g.up(160, 0);
        g.tick(2000);
        eq("[click r]", r.ev.toString(), "同時の2本で叩く＝右");
        // 遅れて着いた2本目が動いた＝スクロール（叩きにも押したままにもしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.step = 10;
        g.down(0, 0, 100, 100);
        g.down(300, 1, 300, 100);
        g.move(320, 1, 300, 140);
        g.move(330, 0, 100, 140);
        g.move(340, 1, 300, 180);
        g.move(350, 0, 100, 180);
        g.up(400, 1);
        g.up(410, 0);
        g.tick(2000);
        ok(r.ev.contains("scroll") && !r.ev.contains("click l") && !r.ev.contains("down"), "遅れた2本目のなぞり＝スクロール（" + r.ev + "）");
        // 切っていれば今までどおり（遅れて着いても2本＝スクロールの扱い・叩いて右）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.down(300, 1, 300, 100);
        g.up(350, 1);
        g.up(360, 0);
        g.tick(2000);
        ok(!r.ev.contains("click l"), "両手を切っている時は2本目の叩きで左を出さない（" + r.ev + "）");
        // 押したまま中に取り消す（画面を離れた）＝必ず離す
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.down(0, 0, 100, 100);
        g.down(400, 1, 600, 300);
        g.move(800, 0, 200, 100);
        g.cancel();
        eq("[down, move, up]", r.ev.toString(), "取り消しで離す");
        // 叩きを切っている（⚙）なら2本目の叩きも出さない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.twoHand = true;
        g.taps = false;
        g.down(0, 0, 100, 100);
        g.down(300, 1, 600, 300);
        g.up(380, 1);
        g.up(400, 0);
        g.tick(2000);
        eq("[]", r.ev.toString(), "叩きが切なら出さない");
    }

    /** 端の帯（叩いた時だけ開く・なぞりは取り違えない・開いている時は外を叩くと閉じる）と、ボタンのパネルの並び。 */
    static void edge() {
        io.github.kobaaiapps.waai.core.Edge e = new io.github.kobaaiapps.waai.core.Edge();
        e.size(800, 400);
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.sideAt(10, 200), "左の帯");
        eq(io.github.kobaaiapps.waai.core.Edge.RIGHT, e.sideAt(790, 200), "右の帯");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.sideAt(10, 20), "上の隅（⚙ の所）は帯でない");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.sideAt(400, 200), "真ん中");
        e.down(0, 10, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.up(120), "帯を叩く＝開く");
        e.down(0, 24, 200);   // 帯の中でも引き出す所（16）より内
        e.move(94, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.pullSide(), "引き出す所より内の帯は引き出さない");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.up(150), "帯からなぞった＝カーソル（開かない）");
        e.down(0, 10, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.up(500), "長く押した＝開かない");
        e.down(0, 10, 200);
        e.more();
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.up(100), "2本＝開かない");
        e.down(0, 400, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.up(100), "閉じている時の真ん中の叩き＝ふつうのクリック");
        e.setOpen(true);
        e.down(0, 400, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.CLOSE, e.up(100), "開いている時の外の叩き＝閉じる（クリックにしない）");
        e.down(0, 400, 200);
        e.move(500, 200);
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.up(100), "開いている時もなぞりはカーソル");
        float zone = io.github.kobaaiapps.waai.core.Edge.ZONE_DP;
        ok(zone <= 200, "帯の高さはジェスチャーの戻るから外せる 200dp まで");
        // パネルの並び: どの部品も場所がある・重ならない・スマホの横（パネル 380×300dp＝以前の版で上の文字の帯の下から）で下限の大きさ以上・字が 9sp 以上
        for (int side : new int[]{io.github.kobaaiapps.waai.core.Edge.LEFT, io.github.kobaaiapps.waai.core.Edge.RIGHT}) {
            List<float[]> seen = new ArrayList<>();
            for (String id : io.github.kobaaiapps.waai.core.Edge.DRAWER_IDS) {
                float[] rr = io.github.kobaaiapps.waai.core.Edge.drawerRect(id, side);
                ok(rr != null, id + " の場所がある");
                for (float[] o : seen) ok(rr[2] <= o[0] + 1e-4 || o[2] <= rr[0] + 1e-4 || rr[3] <= o[1] + 1e-4 || o[3] <= rr[1] + 1e-4, id + " が重ならない");
                seen.add(rr);
                float wDp = (rr[2] - rr[0]) * 380 - 6, hDp = (rr[3] - rr[1]) * 300 - 6;
                int[] mn = Layout.minDp(id);
                ok(wDp >= Math.min(mn[0], 40) && hDp >= 40, id + " は押せる大きさ（" + wDp + "×" + hDp + "dp）");
                if (!id.equals("text") && !id.equals("strip"))
                    ok(Layout.fitTextSp(Layout.label(id), wDp, hDp, 22) >= Layout.MIN_TEXT_SP, id + " の字が入る");
            }
        }
        ok(io.github.kobaaiapps.waai.core.Edge.drawerRect("strip", io.github.kobaaiapps.waai.core.Edge.LEFT)[2] == 1f, "左から出た板の帯はパッド側（右端）");
        ok(io.github.kobaaiapps.waai.core.Edge.drawerRect("strip", io.github.kobaaiapps.waai.core.Edge.RIGHT)[0] == 0f, "右から出た板の帯はパッド側（左端）");
        eq(null, io.github.kobaaiapps.waai.core.Edge.drawerRect("text", io.github.kobaaiapps.waai.core.Edge.LEFT), "1.17: 文字の欄は板に入れない（上の帯）");
    }

    /** 端から内へなぞってパネルを引き出す（どこから・どれだけで引き出す・半分で開く／閉じる・カーソルとの分け・ナビの形）。 */
    static void pull() {
        final int L = io.github.kobaaiapps.waai.core.Edge.LEFT, R = io.github.kobaaiapps.waai.core.Edge.RIGHT, NO = io.github.kobaaiapps.waai.core.Edge.NONE;
        final int PULLED = io.github.kobaaiapps.waai.core.Edge.PULLED, BACK = io.github.kobaaiapps.waai.core.Edge.BACK;
        // ナビの形: navigation_mode が読めればそれ・読めなければ systemGestures の左右
        ok(!io.github.kobaaiapps.waai.core.Edge.gestureNav(0, 0, 0), "3つの釦（ZenFone 5 の 0）");
        ok(!io.github.kobaaiapps.waai.core.Edge.gestureNav(0, 0, 126), "3つの釦の横（ナビのバーの側だけ幅）");
        ok(!io.github.kobaaiapps.waai.core.Edge.gestureNav(1, 50, 50), "2つの釦");
        ok(io.github.kobaaiapps.waai.core.Edge.gestureNav(2, 0, 0), "ジェスチャー（2）");
        ok(io.github.kobaaiapps.waai.core.Edge.gestureNav(-1, 63, 63), "読めない・左右に幅＝ジェスチャー");
        ok(!io.github.kobaaiapps.waai.core.Edge.gestureNav(-1, 0, 126), "読めない・片側だけ＝3つの釦のナビのバー");
        ok(io.github.kobaaiapps.waai.core.Edge.GRAB_DP < io.github.kobaaiapps.waai.core.Edge.BAND_DP, "1.17 の引き出す所は叩く帯より細い");

        io.github.kobaaiapps.waai.core.Edge e = new io.github.kobaaiapps.waai.core.Edge();
        e.size(800, 400);
        // 3つのボタンのナビ＝端の縦の全部
        eq(L, e.grabAt(5, 20), "3つの釦: 上の方の端も");
        eq(R, e.grabAt(795, 390), "3つの釦: 下の方の右の端も");
        eq(L, e.grabAt(-30, 200), "パッドの外の余白（左）も端");
        eq(R, e.grabAt(830, 200), "パッドの外の余白（右）も端");
        eq(NO, e.grabAt(20, 200), "引き出す所（16）より内");
        eq(NO, e.grabAt(5, 450), "パッドより下");
        // ジェスチャーのナビ＝戻るから外した帯の高さの中だけ
        e.gestureNav = true;
        eq(NO, e.grabAt(5, 20), "ジェスチャー: 帯の高さの外は戻るに任せる");
        eq(L, e.grabAt(5, 200), "ジェスチャー: 帯の高さの中");
        e.gestureNav = false;

        // 左から引き出して半分を超えて離す＝開き切る（パネルの端が指に付く: しまった端 -50・出た端 350）
        e.down(0, 5, 100);
        eq(L, e.pullSide(), "端から始めた＝カーソルにしない");
        e.move(15, 100);
        ok(!e.pulling(), "slop までは引き出さない");
        e.move(40, 100);
        ok(e.pulling(), "内へ slop を超えた＝引き出す");
        eq(0.625f, e.pull(200, -50, 350), "出た割合＝指の所に板の端");
        eq(PULLED, e.up(400), "半分を超えて離した＝開き切る（時間がかかっても）");
        // 半分を超えてから戻した＝閉じる
        e.down(0, 5, 100);
        e.move(250, 100);
        e.pull(250, -50, 350);
        e.move(60, 100);
        e.pull(60, -50, 350);
        eq(BACK, e.up(300), "戻して離した＝閉じる");
        // 右から
        e.down(0, 795, 100);
        eq(R, e.pullSide(), "右の端");
        e.move(700, 100);
        ok(e.pulling(), "右から内（左）へ");
        eq(0.875f, e.pull(500, 850, 450), "右の板の出た割合");
        eq(PULLED, e.up(200), "右も半分を超えて開き切る");
        eq(0f, e.pull(-100, -50, 350), "出た割合は 0 より下にならない");
        eq(1f, e.pull(1000, -50, 350), "出た割合は 1 を超えない");
        // 縦・外へのなぞりは引き出さず、その時からパッドへ流す（released）
        e.down(0, 5, 100);
        e.move(5, 115);
        ok(!e.pulling() && !e.released(), "slop までは決めない（止めておく）");
        e.move(5, 300);
        ok(!e.pulling(), "端から縦＝引き出さない");
        ok(e.released(), "端から縦＝パッドへ流す（カーソル）");
        e.move(300, 300);
        ok(!e.pulling(), "流し始めた後は内へ動いても引き出さない");
        eq(NO, e.up(200), "流した触りは板を動かさない");
        e.down(0, 10, 100);
        e.move(-20, 100);
        ok(e.released() && !e.pulling(), "外へ＝パッドへ流す");
        e.down(0, 5, 100);
        e.move(30, 120);
        ok(e.pulling(), "斜めでも内への動きが縦以上なら引き出す");
        e.down(0, 5, 100);
        e.move(20, 130);
        ok(e.pulling(), "1.19: 縦の方が大きい斜めでも内へ slop/2 以上・縦の半分以上なら引き出す");
        e.down(0, 5, 100);
        e.move(12, 150);
        ok(!e.pulling() && !e.released(), "1.19: 縦寄り（内 7・縦 50）は 3×slop まで決めずに止める");
        e.move(12, 170);
        ok(e.released() && !e.pulling(), "1.19: 縦に 3×slop を超えた＝カーソルへ流す");
        // 2本目が先に来た＝引き出さない（流しもしない）
        e.down(0, 5, 100);
        e.more();
        e.move(200, 100);
        ok(!e.pulling(), "2本目の後は引き出さない");
        ok(e.released(), "1.19（査読 重1）: 決まる前の2本目＝パッドへ流す（2本の触りを捨てない）");
        // 引き出し中に2本目が着いても作り直さない＝離せば必ず開くか閉じるに落ちる
        for (float at : new float[]{250, 60}) {
            e.down(0, 5, 100);
            e.move(100, 100);
            e.pull(100, -50, 350);
            e.more();   // 2本目（パッド自身の触り・同じ流れの POINTER_DOWN のどちらも呼ぶ側は more）
            e.move(at, 100);
            e.pull(at, -50, 350);
            ok(e.pulling(), "2本目が来ても引き出しは続く");
            int w = e.up(400);
            ok(w == PULLED || w == BACK, "2本目の後も開くか閉じるに落ちる（" + w + "）");
            eq(at > 150 ? PULLED : BACK, w, "半分を超えていれば開く・それ以下は閉じる");
        }
        e.down(0, 5, 100);
        e.move(260, 100);
        e.pull(260, -50, 350);
        ok(e.shown() > io.github.kobaaiapps.waai.core.Edge.HALF, "途切れた時（取り消し）は shown で開くか決める");
        // 端の叩き（帯の中）は今までどおり開く
        e.down(0, 5, 200);
        eq(L, e.up(100), "引き出す所でも叩けば開く");
        // 開いている時は引き出さない（端の触りもふつう）
        e.setOpen(true);
        e.down(0, 5, 100);
        eq(NO, e.pullSide(), "開いている時は引き出さない");
        e.setOpen(false);
    }

    /** 引き出す所の幅（⚙）・斜めの甘さ・カーソルとの分け・出なかった訳（trace）。 */
    static void pull19() {
        final int L = io.github.kobaaiapps.waai.core.Edge.LEFT, R = io.github.kobaaiapps.waai.core.Edge.RIGHT, NO = io.github.kobaaiapps.waai.core.Edge.NONE;
        int[] ch = io.github.kobaaiapps.waai.core.Edge.GRAB_CHOICES_DP;
        eq(ch.length, io.github.kobaaiapps.waai.core.Edge.GRAB_NAMES.length, "幅の名前と値の数");
        for (int i = 1; i < ch.length; i++) ok(ch[i] > ch[i - 1], "幅は細い順");
        eq(24, ch[io.github.kobaaiapps.waai.core.Edge.GRAB_DEFAULT], "既定は 24dp（1.17 の 16dp より広い）");
        eq(io.github.kobaaiapps.waai.core.Edge.GRAB_DEFAULT, io.github.kobaaiapps.waai.core.Edge.clampGrab(-1), "壊れた値は既定");
        eq(io.github.kobaaiapps.waai.core.Edge.GRAB_DEFAULT, io.github.kobaaiapps.waai.core.Edge.clampGrab(9), "範囲の外は既定");
        eq(3, io.github.kobaaiapps.waai.core.Edge.clampGrab(3), "とても広い");

        // スマホ（密度 2.625）: 幅は dp に掛けた px（以前は 16 px のままだった＝約 6dp）
        float d = 2.625f;
        io.github.kobaaiapps.waai.core.Edge e = new io.github.kobaaiapps.waai.core.Edge();
        e.size(2000, 800);
        e.slop = 10 * d;
        e.grab = ch[io.github.kobaaiapps.waai.core.Edge.GRAB_DEFAULT] * d;   // 63 px
        eq(L, e.grabAt(50, 400), "端から 19dp（50px）は引き出す所（1.18 は 16px＝外だった）");
        eq(R, e.grabAt(2000 - 60, 400), "右も端から 23dp は中");
        eq(NO, e.grabAt(70, 400), "端から 27dp は外（24dp の幅）");
        e.grab = ch[3] * d;
        eq(L, e.grabAt(110, 400), "とても広い（44dp）なら 42dp も中");
        e.grab = ch[io.github.kobaaiapps.waai.core.Edge.GRAB_DEFAULT] * d;

        // 斜め 60°（内 30・縦 52dp）＝引き出す
        e.down(0, 20, 400);
        e.move(20, 20 + 30 * d, 400 + 52 * d);
        ok(e.pulling(), "斜め 60° でも内へ動いていれば引き出す");
        // ほぼ縦（内 3dp・縦 40dp）＝決めずに止め、縦 30dp を超えた時点で流す
        e.down(0, 20, 400);
        e.move(20, 20 + 3 * d, 400 + 25 * d);
        ok(!e.pulling() && !e.released(), "縦 25dp までは決めない");
        e.move(30, 20 + 3 * d, 400 + 40 * d);
        ok(e.released() && !e.pulling(), "縦 30dp を超えた＝カーソルへ流す（端の近くのカーソルが板にならない）");
        // 外へ＝すぐ流す
        e.down(0, 40, 400);
        e.move(20, 40 - 12 * d, 400 + 4 * d);
        ok(e.released(), "外へ（slop の半分を超えて）＝流す");
        // 端の近くから始めたカーソル（引き出す所の外）は引き出さない
        e.down(0, 30 * d, 400);
        eq(NO, e.pullSide(), "端から 30dp で始めた触りは引き出す所の外");
        e.move(20, 200 * d, 400);
        ok(!e.pulling(), "内へなぞってもカーソル");

        // trace: 端の近く（幅＋24dp）の触りだけ・1回だけ・訳と数が入る
        e.down(1000, 20, 400);
        e.move(1140, 20 + 3 * d, 400 + 40 * d);
        String t = e.trace(d, 24 * d, 1300);
        ok(t != null && t.contains("左") && t.contains("縦に動いた") && t.contains("幅 24dp") && t.contains("140ms"), "訳の行: " + t);
        eq(null, e.trace(d, 24 * d, 1300), "同じ触りは1回だけ");
        e.down(0, 1000, 400);
        eq(null, e.trace(d, 24 * d, 10), "真ん中の触りは出さない");
        e.down(0, 2000 - 100, 400);   // 右の端から 38dp（幅の外・近く）
        String t2 = e.trace(d, 24 * d, 10);
        ok(t2 != null && t2.contains("右") && t2.contains("引き出す所＝外"), "近いが外の触りも出す: " + t2);
        e.down(0, 20, 400);
        e.move(30, 20 + 30 * d, 400);
        e.pull(20 + 30 * d, -500, 600);
        String t3 = e.trace(d, 24 * d, 200);
        ok(t3 != null && t3.contains("引き出した") && t3.contains("出た "), "引き出した触り: " + t3);
        e.down(0, 20, 400);
        e.more(30);
        String t4 = e.trace(d, 24 * d, 50);
        ok(t4 != null && t4.contains("2本目が先") && t4.contains("30ms"), "2本目: " + t4);
        ok(e.released(), "2本目が先＝パッドへ流す");

        // 決まらないまま 250ms を過ぎて動いていれば流す（縦寄りの細かいなぞりを捨てない）
        e.down(0, 20, 400);
        e.move(100, 20 + 2 * d, 400 + 12 * d);
        ok(!e.released() && !e.pulling(), "250ms までは止める");
        e.move(300, 20 + 2 * d, 400 + 14 * d);
        ok(e.released() && !e.pulling(), "250ms を過ぎた＝カーソルへ");
        e.down(0, 20, 400);
        e.move(400, 20 + 1, 400);
        ok(!e.released() && !e.pulling(), "動いていない（slop 以内）は時間がたっても止めたまま（離せば叩き）");
        // 引き出す所の内側寄り（端から 18dp）で始めた斜め 60° のなぞりはパネルにしない（45° まで）・端にごく近い所からは 63° まで
        e.down(0, 18 * d, 400);
        e.move(20, 18 * d + 8 * d, 400 + 14 * d);
        ok(!e.pulling(), "内側寄りからの斜め 60°（内 8・縦 14dp）は引き出さない＝カーソルの弧");
        e.down(0, 18 * d, 400);
        e.move(20, 18 * d + 14 * d, 400 + 12 * d);
        ok(e.pulling(), "内側寄りでも 45° より横なら引き出す");
        e.down(0, 5 * d, 400);
        e.move(20, 5 * d + 8 * d, 400 + 14 * d);
        ok(e.pulling(), "端にごく近い所からは斜め 60° でも引き出す");
    }

    /** パネルの大きさ（範囲と下限）・ボタンの並び（読み戻し・壊れた値・入れ替え・場所）。 */
    static void drawer19() {
        int[] sc = io.github.kobaaiapps.waai.core.Edge.SCALES;
        eq(70, sc[0], "下は 70%");
        eq(130, sc[sc.length - 1], "上は 130%");
        eq(100, sc[io.github.kobaaiapps.waai.core.Edge.SCALE_DEFAULT], "既定は今の大きさ");
        eq(io.github.kobaaiapps.waai.core.Edge.SCALE_DEFAULT, io.github.kobaaiapps.waai.core.Edge.clampScale(99), "壊れた値は既定");
        float[] mn = io.github.kobaaiapps.waai.core.Edge.minPanelDp();
        // 100% は以前と同じ（横＝幅の半分・400dp まで・高さ全部／縦＝9 割）
        float[] a = io.github.kobaaiapps.waai.core.Edge.panelDp(783, 330, true, 100);
        eq(391.5f, a[0], "横 100%＝幅の半分");
        eq(330f, a[1], "横 100%＝高さ全部");
        eq(400f, io.github.kobaaiapps.waai.core.Edge.panelDp(1000, 330, true, 100)[0], "横 100%＝400dp まで");
        float[] b = io.github.kobaaiapps.waai.core.Edge.panelDp(387, 600, false, 100);
        eq(387 * 0.9f, b[0], "縦 100%＝9 割");
        // スマホの横（783×330dp）・縦（387×640dp）で全段: 大きいほど広く・下限を割らない・出られる所を超えない
        for (boolean land : new boolean[]{true, false}) {
            float aw = land ? 783 : 387, ah = land ? 330 : 640;
            float pw = 0, ph = 0;
            for (int pct : sc) {
                float[] s = io.github.kobaaiapps.waai.core.Edge.panelDp(aw, ah, land, pct);
                ok(s[0] >= pw - 1e-3 && s[1] >= ph - 1e-3, (land ? "横 " : "縦 ") + pct + "% は前の段より小さくない");
                ok(s[0] >= mn[0] - 1e-3 && s[1] >= mn[1] - 1e-3, (land ? "横 " : "縦 ") + pct + "% は下限以上（" + s[0] + "×" + s[1] + "）");
                ok(s[0] <= aw && s[1] <= ah, pct + "% は出られる所の中");
                pw = s[0];
                ph = s[1];
                // 下限の大きさでも、どの並びでもボタンが 44dp 以上・字が 9sp 以上入る
                checkCells(s[0], s[1], io.github.kobaaiapps.waai.core.Edge.ORDER);
            }
        }
        ok(io.github.kobaaiapps.waai.core.Edge.panelDp(783, 330, true, 70)[0] < io.github.kobaaiapps.waai.core.Edge.panelDp(783, 330, true, 100)[0], "横 70% は小さい");
        ok(io.github.kobaaiapps.waai.core.Edge.panelDp(783, 330, true, 130)[0] > io.github.kobaaiapps.waai.core.Edge.panelDp(783, 330, true, 100)[0], "横 130% は大きい");
        ok(io.github.kobaaiapps.waai.core.Edge.panelDp(387, 640, false, 70)[1] < 640, "縦 70% は高さも縮む");
        float[] tiny = io.github.kobaaiapps.waai.core.Edge.panelDp(200, 150, true, 70);
        ok(tiny[0] <= 200 && tiny[1] <= 150, "出られる所が下限より狭ければそれまで");
        checkCells(mn[0], mn[1], io.github.kobaaiapps.waai.core.Edge.ORDER);

        // 並び
        String[] def = io.github.kobaaiapps.waai.core.Edge.ORDER;
        eq(15, def.length, "釦は 15");
        int sum = 0;
        for (int n2 : io.github.kobaaiapps.waai.core.Edge.ROW_SIZES) sum += n2;
        eq(def.length, sum, "段の数の合計＝釦の数");
        java.util.Set<String> drawerIds = new java.util.HashSet<>(java.util.Arrays.asList(io.github.kobaaiapps.waai.core.Edge.DRAWER_IDS));
        for (String id : def) ok(drawerIds.contains(id), id + " は板の部品");
        ok(java.util.Arrays.equals(def, io.github.kobaaiapps.waai.core.Edge.parseOrder(null)), "無ければ最初の並び");
        String[] sw = io.github.kobaaiapps.waai.core.Edge.swap(def, 0, 14);
        eq("k_right", sw[0], "入れ替え");
        eq("left", sw[14], "入れ替え（相手）");
        eq("left", def[0], "元の並びは変えない");
        String saved = io.github.kobaaiapps.waai.core.Edge.orderString(sw);
        ok(java.util.Arrays.equals(sw, io.github.kobaaiapps.waai.core.Edge.parseOrder(saved)), "覚えた並びを読み戻せる");
        for (String bad : new String[]{"", "left", saved + ",x", saved.replace("k_right", "left"), saved.replace("k_right", "nope"),
                saved.replace("hold", ""), "a,b,c,d,e,f,g,h,i,j,k,l,m,n,o"})
            ok(java.util.Arrays.equals(def, io.github.kobaaiapps.waai.core.Edge.parseOrder(bad)), "壊れた値は最初の並び: " + bad);
        ok(java.util.Arrays.equals(def, io.github.kobaaiapps.waai.core.Edge.swap(def, -1, 3)), "範囲の外の入れ替えは何もしない");
        // 入れ替えた並びの場所: 入れ替えた2つのマス目が入れ替わる・ほかは同じ
        for (int side : new int[]{io.github.kobaaiapps.waai.core.Edge.LEFT, io.github.kobaaiapps.waai.core.Edge.RIGHT}) {
            float sf = io.github.kobaaiapps.waai.core.Edge.STRIP_FRAC;
            ok(java.util.Arrays.equals(io.github.kobaaiapps.waai.core.Edge.drawerRect("left", side), io.github.kobaaiapps.waai.core.Edge.drawerRect("k_right", side, sw, sf)),
                    "入れ替えた釦は相手の升目へ");
            ok(java.util.Arrays.equals(io.github.kobaaiapps.waai.core.Edge.drawerRect("esc", side), io.github.kobaaiapps.waai.core.Edge.drawerRect("esc", side, sw, sf)),
                    "ほかは同じ升目");
        }
        // どんな並びでも（全部を順にずらした並びで）重ならず全部に場所がある
        String[] rot = new String[def.length];
        for (int i = 0; i < def.length; i++) rot[i] = def[(i + 5) % def.length];
        checkCells(mn[0], mn[1], rot);
        // 帯の幅: 細いパネルでは 48dp を割らない
        float iwMin = mn[0] - 2 * io.github.kobaaiapps.waai.core.Edge.INSET_DP;
        ok(io.github.kobaaiapps.waai.core.Edge.stripFrac(iwMin) * iwMin - io.github.kobaaiapps.waai.core.Edge.GAP_DP >= io.github.kobaaiapps.waai.core.Edge.MIN_STRIP_DP - 1e-3, "帯は 48dp 以上");
        eq(io.github.kobaaiapps.waai.core.Edge.STRIP_FRAC, io.github.kobaaiapps.waai.core.Edge.stripFrac(500), "広い板では今の割合");
    }

    /** パネル wDp×hDp で、並び order のボタンが全部 44dp 以上・重ならない・字が入る（左右どちらから出ても）。 */
    static void checkCells(float wDp, float hDp, String[] order) {
        float iw = wDp - 2 * io.github.kobaaiapps.waai.core.Edge.INSET_DP, ih = hDp - 2 * io.github.kobaaiapps.waai.core.Edge.INSET_DP;
        float sf = io.github.kobaaiapps.waai.core.Edge.stripFrac(iw);
        int g = io.github.kobaaiapps.waai.core.Edge.GAP_DP;
        for (int side : new int[]{io.github.kobaaiapps.waai.core.Edge.LEFT, io.github.kobaaiapps.waai.core.Edge.RIGHT}) {
            List<float[]> seen = new ArrayList<>();
            for (String id : io.github.kobaaiapps.waai.core.Edge.DRAWER_IDS) {
                float[] q = io.github.kobaaiapps.waai.core.Edge.drawerRect(id, side, order, sf);
                ok(q != null, id + " の場所がある");
                for (float[] o : seen) ok(q[2] <= o[0] + 1e-4 || o[2] <= q[0] + 1e-4 || q[3] <= o[1] + 1e-4 || o[3] <= q[1] + 1e-4, id + " が重ならない");
                seen.add(q);
                float w = (q[2] - q[0]) * iw - g, h = (q[3] - q[1]) * ih - g;
                if (id.equals("strip")) {
                    ok(w >= io.github.kobaaiapps.waai.core.Edge.MIN_STRIP_DP - 1e-3, "帯の幅 " + w);
                    continue;
                }
                ok(w >= io.github.kobaaiapps.waai.core.Edge.MIN_KEY_DP - 1e-3 && h >= io.github.kobaaiapps.waai.core.Edge.MIN_KEY_DP - 1e-3,
                        id + " は押せる大きさ（" + w + "×" + h + "dp・板 " + wDp + "×" + hDp + "）");
                ok(Layout.fitTextSp(Layout.label(id), w, h, 22) >= Layout.MIN_TEXT_SP, id + " の字が入る（" + w + "dp）");
            }
        }
    }

    /** 3本の指で揃って短く叩く＝tap3（Ctrl＋Enter）。揃わない・長い・動いた・4本・切は出さない。 */
    static void tap3() {
        Rec r;
        io.github.kobaaiapps.waai.core.Gesture g;
        for (boolean twoHand : new boolean[]{false, true}) {
            r = new Rec();
            g = new io.github.kobaaiapps.waai.core.Gesture(r);
            g.twoHand = twoHand;
            g.tap3 = true;
            g.down(0, 0, 100, 100);
            g.down(40, 1, 200, 100);
            g.down(90, 2, 300, 100);
            g.up(180, 1);
            g.up(190, 0);
            g.up(200, 2);
            g.tick(2000);
            eq("[tap3]", r.ev.toString(), "3本で揃って叩く＝tap3（両手 " + twoHand + "）");
        }
        // 3本目が遅い（150ms より後）＝揃っていない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        g.down(0, 0, 100, 100);
        g.down(40, 1, 200, 100);
        g.down(200, 2, 300, 100);
        g.up(250, 0);
        g.up(260, 1);
        g.up(270, 2);
        g.tick(2000);
        eq("[]", r.ev.toString(), "3本目が遅い＝出さない（右クリックも出さない）");
        // 長く置いた
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.down(20, 2, 300, 100);
        g.up(500, 0);
        g.up(500, 1);
        g.up(500, 2);
        eq(false, r.ev.contains("tap3"), "長く置いた＝出さない");
        // 3本でなぞった
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.down(20, 2, 300, 100);
        for (int i = 1; i <= 10; i++) for (int id = 0; id < 3; id++) g.move(20 + i * 10, id, 100 + id * 100, 100 + i * 20);
        g.up(150, 0);
        g.up(150, 1);
        g.up(150, 2);
        eq(false, r.ev.contains("tap3"), "3本でなぞった＝出さない");
        // 4本
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        for (int id = 0; id < 4; id++) g.down(id * 10, id, 100 + id * 100, 100);
        for (int id = 0; id < 4; id++) g.up(150, id);
        eq("[]", r.ev.toString(), "4本＝出さない");
        // ⚙ で切
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = false;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.down(20, 2, 300, 100);
        for (int id = 0; id < 3; id++) g.up(150, id);
        eq("[]", r.ev.toString(), "切なら出さない");
        // 2本で叩く（右）は今までどおり
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.up(150, 0);
        g.up(150, 1);
        eq("[click r]", r.ev.toString(), "2本で叩く＝右のまま");
        // 叩く＝クリックを切っていても3本は効く（別の入り切り）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.tap3 = true;
        g.taps = false;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        g.down(20, 2, 300, 100);
        for (int id = 0; id < 3; id++) g.up(150, id);
        eq("[tap3]", r.ev.toString(), "叩く＝クリックが切でも3本は効く");

        // 持ち直し・掴みは数えない（広がり 120・パッドの縁 16・上のバーの下 24 を除いた所＝試験は 1px＝1dp）
        float[] area = {16, 80, 784, 384};   // パッド 800×400・上のバーの下の端 56＋24
        ok(io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{300, 200}, {350, 190}, {400, 210}}, 120, area), "指3本ほどの広がり（100）・真ん中＝数える");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{200, 200}, {300, 200}, {330, 200}}, 120, area), "広がり 130＝手のひら＝数えない");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{10, 200}, {60, 200}, {100, 200}}, 120, area), "1点が左の縁（16 の中）＝数えない");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{700, 200}, {750, 200}, {790, 200}}, 120, area), "1点が右の縁＝数えない");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{300, 390}, {350, 350}, {400, 350}}, 120, area), "1点が下の縁＝数えない");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{300, 70}, {350, 120}, {400, 120}}, 120, area), "1点が上の帯の下 24 の中＝数えない");
        ok(io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{300, 80}, {350, 120}, {400, 120}}, 120, area), "上の帯の下 24 ちょうどの外＝数える");
        ok(!io.github.kobaaiapps.waai.core.Gesture.tap3Ok(new float[][]{{300, 200}, {350, 200}, null}, 120, area), "2本しかない＝数えない");
        // Gesture に入れて: 広い3本・縁の3本は出さない・揃った3本は出す
        for (float[][] pts : new float[][][]{{{200, 200}, {300, 200}, {330, 200}}, {{10, 200}, {60, 200}, {100, 200}}, {{300, 200}, {350, 190}, {400, 210}}}) {
            r = new Rec();
            g = new io.github.kobaaiapps.waai.core.Gesture(r);
            g.tap3 = true;
            g.tap3Spread = 120;
            g.tap3Area = area;
            for (int id = 0; id < 3; id++) g.down(id * 20, id, pts[id][0], pts[id][1]);
            for (int id = 0; id < 3; id++) g.up(150, id);
            boolean want = pts[0][0] == 300;
            eq(want ? "[tap3]" : "[]", r.ev.toString(), "Gesture の3本の形（" + pts[0][0] + "）");
        }
    }

    /** Ctrl＋Enter の送る並び（Bluetooth は文字の列の後ろ・USB は mod で挟む・段の Ctrl は残す・古いサーバーは断る）。 */
    static void ctrlEnter() {
        final List<Runnable> queued = new ArrayList<>();
        FakeBt b = new FakeBt();
        final boolean[] mods = {true};
        FakeTcp u = new FakeTcp() {
            public boolean mods() {
                return mods[0];
            }
        };
        Out o = new Out(u, new FakeTcp(), b, new Out.Runner() {
            public void run(Runnable r) {
                queued.add(r);   // 裏の列（一度に流す）
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.BT);
        o.setImeOff(false);
        b.sent.clear();
        eq(Out.Res.OK, o.text("a"), "a を打つ（列に並ぶ）");
        eq(Out.Res.OK, o.ctrlEnter(), "Ctrl＋Enter（列に並ぶ）");
        eq(0, b.sent.size(), "列を流すまで何も出ない＝key のように先に出ない");
        for (Runnable r : new ArrayList<>(queued)) r.run();
        eq("[1:0000040000000000, 1:0000000000000000, 1:0100280000000000, 1:0000000000000000]", b.sent.toString(),
                "字（a）を打ち終えてから Ctrl＋Enter・最後は全部離す");
        // 段の Ctrl が固定なら Ctrl は残す
        queued.clear();
        o.setCtrl(Out.CTRL_LOCK);
        o.key("tab");
        b.sent.clear();
        o.ctrlEnter();
        for (Runnable r : new ArrayList<>(queued)) r.run();
        eq("[1:0100280000000000, 1:0100000000000000]", b.sent.toString(), "固定の Ctrl は離さない");
        eq(Out.CTRL_LOCK, o.ctrl(), "段は変えない");
        o.setCtrl(Out.CTRL_OFF);
        // 道が替わった＝並んでいた Ctrl＋Enter は出さない
        queued.clear();
        o.ctrlEnter();
        o.setRoute(Out.Route.USB);
        b.sent.clear();
        for (Runnable r : new ArrayList<>(queued)) r.run();
        eq(0, b.sent.size(), "道が替わったら出さない");
        // USB: mod ctrl で挟む（字の後ろに並ぶ）
        u.sent.clear();
        o.text("a");
        eq(Out.Res.OK, o.ctrlEnter(), "USB の Ctrl＋Enter");
        eq("[mod ctrl 1, key enter, mod ctrl 0]", u.sent.subList(1, u.sent.size()).toString(), "字の後に mod ctrl 1・key enter・mod ctrl 0");
        mods[0] = false;
        u.sent.clear();
        eq(Out.Res.DOWN, o.ctrlEnter(), "mod を言わない古い受け口は断る");
        eq(0, u.sent.size(), "古い受け口には何も送らない（知らない命令で切られない）");
    }

    /** 以前の Rec: 3本でなぞった向きも記録する。 */
    static final class Rec3 implements io.github.kobaaiapps.waai.core.Gesture.Sink {
        final Rec r = new Rec();

        public void move(int dx, int dy) {
            r.move(dx, dy);
        }

        public void click(char b) {
            r.click(b);
        }

        public void down() {
            r.down();
        }

        public void up() {
            r.up();
        }

        public void scroll(int v, int h) {
            r.scroll(v, h);
        }

        public void tap3() {
            r.tap3();
        }

        public void pinch(float f) {
            r.pinch(f);
        }

        public void swipe3(char d) {
            r.ev.add("swipe3 " + d);
        }
    }

    /**
     * 2本のスクロールの向きの固定・下の左右の帯＝左右のクリック・3本でなぞる・つまむ＝拡大（Ctrl＋ホイールの段の数え）。
     */
    static void gesture162() {
        io.github.kobaaiapps.waai.core.Gesture g;
        Rec r;
        // 向きを決める純粋な関数: 動きが min に届くまでは決めない・大きい方の向き・ちょうど斜めは縦
        eq('\0', io.github.kobaaiapps.waai.core.Gesture.axisOf(3, 4, 10), "届くまでは決めない");
        eq('v', io.github.kobaaiapps.waai.core.Gesture.axisOf(3, 12, 10), "縦");
        eq('h', io.github.kobaaiapps.waai.core.Gesture.axisOf(-12, 3, 10), "横");
        eq('v', io.github.kobaaiapps.waai.core.Gesture.axisOf(8, -8, 10), "ちょうど斜め（45°）は縦");
        eq('h', io.github.kobaaiapps.waai.core.Gesture.axisOf(9, -8, 10), "斜めでも横が大きければ横");
        // 縦になぞり始めたら、途中で横へずれても横は出さない（指を離すまで）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.axisLock = true;
        g.step = 10;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        for (int i = 1; i <= 10; i++) {   // 縦に 60px（横に 3px ずつずれる）
            g.move(10 + i * 10, 0, 100 + i * 3, 100 + i * 6);
            g.move(10 + i * 10, 1, 200 + i * 3, 100 + i * 6);
        }
        for (int i = 1; i <= 10; i++) {   // 途中から横へ大きく
            g.move(120 + i * 10, 0, 130 + i * 8, 160);
            g.move(120 + i * 10, 1, 230 + i * 8, 160);
        }
        g.up(400, 0);
        g.up(400, 1);
        g.tick(1000);
        eq(0, r.sh, "縦で決めたら横は出さない（惰性も）");
        eq(6, r.sv, "縦は全部出す（決めるまで貯めた分も・指を下へ 60px＝上へ6段＝中身が指に付く）");
        // 横で決めたら縦は出さない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.axisLock = true;
        g.step = 10;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 100, 200);
        for (int i = 1; i <= 10; i++) {
            g.move(10 + i * 10, 0, 100 - i * 6, 100 + i * 2);
            g.move(10 + i * 10, 1, 100 - i * 6, 200 + i * 2);
        }
        g.up(400, 0);
        g.up(400, 1);
        eq(0, r.sv, "横で決めたら縦は出さない");
        eq(6, r.sh, "横は出す（指を左へ＝右へ）");
        // 切なら今まで通り両方
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.step = 10;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        for (int i = 1; i <= 10; i++) {
            g.move(10 + i * 10, 0, 100 + i * 5, 100 + i * 5);
            g.move(10 + i * 10, 1, 200 + i * 5, 100 + i * 5);
        }
        g.up(400, 0);
        g.up(400, 1);
        ok(r.sv != 0 && r.sh != 0, "切なら斜めは両方（" + r.sv + "/" + r.sh + "）");
        // 向きを決める前の2本の叩き＝右（固定でも変わらない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.axisLock = true;
        g.down(0, 0, 100, 100);
        g.down(30, 1, 200, 100);
        g.move(60, 0, 103, 101);
        g.up(120, 0);
        g.up(130, 1);
        g.tick(1000);
        eq("[click r]", r.ev.toString(), "固定でも2本で叩く＝右");

        // ---- 下のバー（{左, 上, 右, 下}・真ん中で左右に分ける）
        float[] band = {0, 500, 800, 560};
        eq('l', io.github.kobaaiapps.waai.core.Gesture.bandSide(100, 520, band), "帯の左");
        eq('r', io.github.kobaaiapps.waai.core.Gesture.bandSide(700, 520, band), "帯の右");
        eq('\0', io.github.kobaaiapps.waai.core.Gesture.bandSide(100, 499, band), "帯の上は帯でない");
        eq('\0', io.github.kobaaiapps.waai.core.Gesture.bandSide(100, 561, band), "帯の下（ホームの手振りの所）は帯でない");
        eq('\0', io.github.kobaaiapps.waai.core.Gesture.bandSide(100, 520, null), "切");
        // 帯の右を叩く＝すぐ右クリック（2回目を待たない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 700, 520);
        g.up(80, 0);
        eq("[click r]", r.ev.toString(), "帯の右を叩く＝右（すぐ）");
        // 帯の左を2回叩く＝左を2回（ダブルクリック）・ドラッグの構えにしない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.up(80, 0);
        g.down(150, 0, 100, 520);
        g.up(220, 0);
        g.tick(2000);
        eq("[click l, click l]", r.ev.toString(), "帯の左を2回＝左2回");
        // 叩く＝クリックを切っていても帯は効く（物のボタンと同じ）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.taps = false;
        g.down(0, 0, 100, 520);
        g.up(80, 0);
        eq("[click l]", r.ev.toString(), "叩きが切でも帯は効く");
        // 帯から動き出した＝ただのカーソル（クリックにしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.move(50, 0, 160, 400);
        g.up(100, 0);
        g.tick(2000);
        eq("[move]", r.ev.toString(), "帯からなぞる＝カーソル");
        // 帯の左に1本置いたまま、別の指でなぞる＝押したまま（ドラッグ）・帯の指を離すと離す
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.down(400, 1, 400, 200);
        g.move(450, 1, 430, 200);
        g.move(500, 1, 480, 200);
        g.move(550, 1, 520, 200);
        g.up(600, 1);
        eq("[down, move]", r.ev.toString(), "帯の左に置いたまま＋なぞる＝押したまま");
        g.up(700, 0);
        eq("[down, move, up]", r.ev.toString(), "帯の指を離すと離す");
        eq(120, r.mx, "押した後に全部動く");
        // なぞっている最中に帯の右を叩く＝右クリック（両手を切っていても）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 400, 200);
        g.move(100, 0, 440, 200);
        g.down(300, 1, 700, 520);
        g.up(380, 1);
        g.up(500, 0);
        g.tick(2000);
        eq("[move, click r]", r.ev.toString(), "なぞりながら帯の右を叩く＝右");
        // 帯の右に置いたまま＋なぞる＝押さない（カーソルだけ）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 700, 520);
        g.down(400, 1, 400, 200);
        g.move(500, 1, 480, 200);
        g.up(600, 1);
        g.up(700, 0);
        g.tick(2000);
        eq("[move]", r.ev.toString(), "帯の右に置いたまま＋なぞる＝カーソルだけ（右は押さない）");
        // ほぼ同時の2本（片方が帯）＝今まで通り（2本で叩く＝右・2本でなぞる＝スクロール）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.down(50, 1, 300, 450);
        g.up(150, 1);
        g.up(160, 0);
        g.tick(2000);
        eq("[click r]", r.ev.toString(), "同時の2本で叩く＝右（帯でも）");
        // 帯に置いた指が動いた＝2本のスクロールへ
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.step = 10;
        g.down(0, 0, 100, 520);
        g.down(400, 1, 300, 420);
        for (int i = 1; i <= 8; i++) {   // 帯の指も 12px ずつ（3×slop＝60px を超える＝転がりではない）
            g.move(400 + i * 10, 0, 100, 520 - i * 12);
            g.move(400 + i * 10, 1, 300, 420 - i * 12);
        }
        g.up(500, 0);
        g.up(510, 1);
        g.tick(2000);
        ok(r.ev.contains("scroll") && !r.ev.contains("down") && !r.ev.contains("click l"), "帯の指も動いた＝スクロール（" + r.ev + "）");
        // 帯の親指が少し（6px）ずれてもドラッグになる（カーソルが止まらない・スクロールにしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.move(100, 0, 106, 520);   // 置くまでに 6px
        g.down(400, 1, 400, 200);
        g.move(420, 0, 110, 522);   // 置いた後も少し転がる
        g.move(450, 1, 430, 200);
        g.move(500, 1, 480, 200);
        g.move(550, 1, 520, 200);
        g.up(600, 1);
        g.up(700, 0);
        eq("[move, down, move, up]", r.ev.toString(), "帯の親指が少しずれてもドラッグ（置く前の 6px は1本のカーソル）");
        // 帯の右の親指が少しずれた＋なぞる＝カーソルは止まらない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 700, 520);
        g.down(400, 1, 400, 200);
        g.move(420, 0, 712, 524);
        g.move(450, 1, 430, 200);
        eq(30, r.mx, "右の帯の指がずれてもカーソルはすぐ動く");
        // なぞっている途中に左の帯を 0.4 秒置いた＝クリック（短いドラッグにしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 400, 200);
        g.move(100, 0, 420, 200);
        g.down(300, 1, 100, 520);
        g.move(400, 0, 460, 200);
        g.move(500, 0, 500, 200);
        g.up(700, 1);
        g.up(800, 0);
        eq("[move, click l]", r.ev.toString(), "0.4 秒の帯の叩き＝クリック");
        // 帯に長く置いて離した（押す気がない・手のひら）＝何も出さない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.btnArea = band;
        g.down(0, 0, 100, 520);
        g.up(2000, 0);
        g.tick(4000);
        eq("[]", r.ev.toString(), "帯に長く置いただけ＝出さない");

        // ---- 3本でなぞる（向きを1回だけ）
        eq('\0', io.github.kobaaiapps.waai.core.Gesture.swipeDir(10, 5, 30), "届くまでは決めない");
        eq('l', io.github.kobaaiapps.waai.core.Gesture.swipeDir(-40, 10, 30), "左");
        eq('r', io.github.kobaaiapps.waai.core.Gesture.swipeDir(40, -10, 30), "右");
        eq('u', io.github.kobaaiapps.waai.core.Gesture.swipeDir(5, -40, 30), "上");
        eq('d', io.github.kobaaiapps.waai.core.Gesture.swipeDir(5, 40, 30), "下");
        Rec3 r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.swipe3 = true;
        g.step = 10;
        g.down(0, 0, 100, 300);
        g.down(20, 1, 200, 300);
        g.down(40, 2, 300, 300);
        for (int i = 1; i <= 10; i++)
            for (int k = 0; k < 3; k++) g.move(40 + i * 10, k, 100 * (k + 1), 300 - i * 10);
        g.up(200, 0);
        g.up(200, 1);
        g.up(200, 2);
        g.tick(1000);
        eq("[swipe3 u]", r3.r.ev.toString(), "3本で上へ＝1回だけ（スクロールも惰性も出さない）");
        r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.swipe3 = true;
        g.down(0, 0, 100, 300);
        g.down(20, 1, 200, 300);
        g.down(40, 2, 300, 300);
        for (int i = 1; i <= 10; i++)
            for (int k = 0; k < 3; k++) g.move(40 + i * 10, k, 100 * (k + 1) - i * 10, 300);
        g.up(200, 0);
        g.up(200, 1);
        g.up(200, 2);
        eq("[swipe3 l]", r3.r.ev.toString(), "3本で左へ");
        // 持ち直し（3点が広すぎる・縁）は3本のなぞりにしない（tap3 と同じ守り）
        r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.swipe3 = true;
        g.tap3Spread = 120;
        g.tap3Area = new float[]{16, 16, 784, 584};
        g.down(0, 0, 5, 300);       // 縁
        g.down(20, 1, 100, 300);
        g.down(40, 2, 200, 300);
        for (int i = 1; i <= 10; i++)
            for (int k = 0; k < 3; k++) g.move(40 + i * 10, k, (k == 0 ? 5 : 100 * k), 300 + i * 10);
        g.up(200, 0);
        g.up(200, 1);
        g.up(200, 2);
        ok(!r3.r.ev.toString().contains("swipe3"), "縁に乗った3本はなぞりにしない（" + r3.r.ev + "）");
        // 3本で叩く＝今まで通り tap3（Ctrl＋Enter）
        r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.swipe3 = true;
        g.tap3 = true;
        g.down(0, 0, 100, 300);
        g.down(20, 1, 200, 300);
        g.down(40, 2, 300, 300);
        g.up(120, 0);
        g.up(125, 1);
        g.up(130, 2);
        eq("[tap3]", r3.r.ev.toString(), "3本で叩く＝tap3 のまま");
        // 切なら3本でも今まで通りスクロール
        r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.step = 10;
        g.down(0, 0, 100, 300);
        g.down(20, 1, 200, 300);
        g.down(40, 2, 300, 300);
        for (int i = 1; i <= 10; i++)
            for (int k = 0; k < 3; k++) g.move(40 + i * 10, k, 100 * (k + 1), 300 - i * 10);
        g.up(200, 0);
        g.up(200, 1);
        g.up(200, 2);
        ok(r3.r.ev.contains("scroll") && !r3.r.ev.toString().contains("swipe3"), "切なら3本はスクロール（" + r3.r.ev + "）");
        // 2本でスクロールし始めてから3本目＝スクロールのまま（なぞりは出さない）
        r3 = new Rec3();
        g = new io.github.kobaaiapps.waai.core.Gesture(r3);
        g.swipe3 = true;
        g.step = 10;
        g.down(0, 0, 100, 300);
        g.down(10, 1, 200, 300);
        for (int i = 1; i <= 5; i++) {
            g.move(10 + i * 10, 0, 100, 300 - i * 10);
            g.move(10 + i * 10, 1, 200, 300 - i * 10);
        }
        g.down(100, 2, 300, 250);
        for (int i = 1; i <= 10; i++)
            for (int k = 0; k < 3; k++) g.move(100 + i * 10, k, 100 * (k + 1), 250 - i * 10);
        g.up(300, 0);
        g.up(300, 1);
        g.up(300, 2);
        ok(!r3.r.ev.toString().contains("swipe3"), "スクロールの途中の3本目はなぞりにしない（" + r3.r.ev + "）");

        // ---- つまむ＝拡大（Ctrl＋ホイールの段: 15% ごとに1段・戻すと逆）
        io.github.kobaaiapps.waai.core.Gesture.ZoomSteps z = new io.github.kobaaiapps.waai.core.Gesture.ZoomSteps();
        eq(0, z.add(1.1f), "10% はまだ");
        eq(1, z.add(1.1f), "合わせて 21%＝1段");
        eq(0, z.add(1.05f), "端数は持ち越す");
        eq(-1, z.add(0.7f), "狭める＝逆");
        z.reset();
        eq(2, z.add(1.4f), "40%＝2段（一度に）");
        // 拡大の始めに要る広がりの絶対量（指が近い時の小さな揺れで拡大にしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.pinchOn = true;
        g.pinchMinPx = 30;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 120, 100);   // 間 20px
        g.move(30, 1, 130, 100);   // 30px＝50% 広がったが 10px だけ
        ok(!r.ev.contains("pinch"), "広がりが pinchMinPx に届かない＝拡大にしない（" + r.ev + "）");
        g.move(50, 1, 160, 100);   // 60px＝40px 広がった
        ok(r.ev.contains("pinch"), "届いたら拡大（" + r.ev + "）");
    }

    /** 3本でなぞる鍵（Bluetooth は HID の Win・網の道は caps gest のサーバーだけ）と、つまむ＝Ctrl＋ホイール。 */
    static void out162() {
        final boolean[] gest = {true}, mods = {true};
        FakeTcp u = new FakeTcp() {
            public boolean gestOk() {
                return gest[0];
            }

            public boolean mods() {
                return mods[0];
            }

            public boolean shiftOk() {
                return mods[0];
            }
        };
        FakeBt b = new FakeBt();
        final long[] now = {0};
        Out o = new Out(u, new FakeTcp(), b, run128(), clock128(now));
        o.setRoute(Out.Route.USB);
        ok(o.gestOk(), "受け口が gest を言う");
        eq(Out.Res.OK, o.gestKey("wintab"), "Win＋Tab");
        eq(Out.Res.OK, o.gestKey("wind"), "Win＋D");
        eq(Out.Res.OK, o.gestKey("alttab"), "Alt＋Tab");
        eq("[key wintab, key wind, key alttab]", u.sent.toString(), "key の行で");
        eq(Out.Res.DOWN, o.gestKey("enter"), "なぞりの鍵でない名前は断る");
        gest[0] = false;
        u.sent.clear();
        ok(!o.gestOk(), "古い受け口");
        eq(Out.Res.DOWN, o.gestKey("wintab"), "古い受け口には Win の鍵を送らない（知らない名前で切られる）");
        eq(Out.Res.OK, o.gestKey("alttab"), "Alt＋Tab は前からある");
        eq("[key alttab]", u.sent.toString(), "Win は送っていない");
        // つまむ＝Ctrl＋ホイール（USB: mod ctrl で挟む）
        u.sent.clear();
        eq(Out.Res.OK, o.ctrlWheel(2), "Ctrl＋ホイール");
        eq("[mod ctrl 1, wheel 2, mod ctrl 0]", u.sent.toString(), "mod ctrl で挟む");
        o.setCtrl(Out.CTRL_LOCK);
        o.key("tab");
        u.sent.clear();
        o.ctrlWheel(-1);
        eq("[wheel -1]", u.sent.toString(), "固定の Ctrl を押している時は挟まない（離さない）");
        // 段の Ctrl・Shift を押していても3本の鍵には付けない（Ctrl＋Win＋D＝新しい仮想デスクトップにしない）
        u.sent.clear();
        gest[0] = true;
        o.gestKey("wind");
        o.gestKey("alttab");
        eq("[mod ctrl 0, key wind, mod ctrl 1, mod ctrl 0, key alttab, mod ctrl 1]", u.sent.toString(), "押している Ctrl は離して打ち、押し直す");
        o.setCtrl(Out.CTRL_OFF);
        o.setShift(Out.CTRL_LOCK);
        o.key("tab");
        u.sent.clear();
        o.ctrlWheel(1);
        eq("[mod shift 0, mod ctrl 1, wheel 1, mod ctrl 0, mod shift 1]", u.sent.toString(), "Shift を外して Ctrl＋ホイール");
        o.setShift(Out.CTRL_OFF);
        ok(o.canCtrlWheel(), "mod を言う受け口＝つまむ拡大を送れる");
        mods[0] = false;
        ok(!o.canCtrlWheel(), "古い受け口＝つまむ拡大は入れない（スクロールのまま）");
        u.sent.clear();
        eq(Out.Res.DOWN, o.ctrlWheel(1), "mod を言わない古い受け口は断る");
        eq(0, u.sent.size(), "何も送らない");
        // Bluetooth: HID の Win（GUI）・Ctrl＋ホイール
        o.setRoute(Out.Route.BT);
        ok(o.gestOk(), "Bluetooth は HID で Win を出せる");
        b.sent.clear();
        eq(Out.Res.OK, o.gestKey("wintab"), "BT の Win＋Tab");
        eq("[1:08002b0000000000, 1:0000000000000000]", b.sent.toString(), "GUI＋Tab を押して離す");
        b.sent.clear();
        o.gestKey("wind");
        eq("[1:0800070000000000, 1:0000000000000000]", b.sent.toString(), "GUI＋D");
        b.sent.clear();
        eq(Out.Res.OK, o.ctrlWheel(1), "BT の Ctrl＋ホイール");
        eq("[1:0100000000000000, 2:0000000100, 1:0000000000000000]", b.sent.toString(), "Ctrl を押す・ホイール・離す");
        // BT: 段の Ctrl を押していても Win の鍵は GUI だけ・後で段の Ctrl に戻す
        o.setCtrl(Out.CTRL_LOCK);
        o.key("tab");
        b.sent.clear();
        o.gestKey("wind");
        eq("[1:0800070000000000, 1:0100000000000000]", b.sent.toString(), "GUI＋D だけ・離した後は段の Ctrl");
        o.setCtrl(Out.CTRL_OFF);
    }

    /** 触らなければ暗くする（時間・出ている物・指が乗っている）と、戻す最初の触りを捨てる。 */
    static void dim() {
        io.github.kobaaiapps.waai.core.Dim d = new io.github.kobaaiapps.waai.core.Dim();
        eq(120000L, d.after, "既定は 2 分");
        eq("2分", io.github.kobaaiapps.waai.core.Dim.NAMES[io.github.kobaaiapps.waai.core.Dim.DEFAULT], "既定の名前");
        eq(0L, io.github.kobaaiapps.waai.core.Dim.AFTER_MS[0], "切がある");
        eq(io.github.kobaaiapps.waai.core.Dim.DEFAULT, io.github.kobaaiapps.waai.core.Dim.clamp(99), "知らない選びは既定");
        d.wake(0);
        ok(!d.tick(119999, false), "2 分の手前は暗くしない");
        ok(d.tick(120000, false), "2 分で暗くする");
        // 戻す最初の触り（2本目も・離すまで）は捨てる
        ok(d.down(130000), "暗い時の触り＝捨てる（戻す）");
        ok(!d.dark(), "触ったら戻る");
        ok(d.down(130050), "同じ触りの2本目も捨てる");
        ok(d.up(130100, false), "1本離れても捨てたまま");
        ok(d.eating(), "まだ捨てている");
        d.touched(130150);
        ok(d.up(130200, true), "全部離れる所まで捨てる");
        ok(!d.eating(), "離したら終わり");
        ok(!d.down(130300), "次の触りはふつう（PC へ）");
        ok(!d.up(130350, true), "次の触りの離しもふつう");
        // 触ると数え直し
        d.touched(200000);
        ok(!d.tick(319999, false), "触った時から数え直す");
        ok(d.tick(320000, false), "触ってから 2 分");
        d.down(330000);
        d.up(330010, true);
        // キーボード・⚙ 等が出ている間は暗くせず、無くなった時から数える
        ok(!d.tick(500000, true), "出ている間は暗くしない");
        ok(!d.tick(619999, false), "無くなった時から数える");
        ok(d.tick(620000, false), "無くなってから 2 分");
        d.down(630000);
        d.up(630010, true);
        // 指が乗っている間（動かさなくても）は暗くしない
        d.down(700000);
        ok(!d.tick(900000, false), "指が乗っている間は暗くしない");
        d.up(900000, true);
        ok(!d.tick(1019999, false), "離した時から数える");
        ok(d.tick(1020000, false), "離してから 2 分");
        // 切
        io.github.kobaaiapps.waai.core.Dim off = new io.github.kobaaiapps.waai.core.Dim();
        off.after = 0;
        off.wake(0);
        ok(!off.tick(100000000L, false), "切なら暗くしない");
        // 画面に戻った（wake）＝捨てる触り・指の数は消える
        d.wake(2000000);
        ok(!d.dark() && !d.eating(), "戻った時は明るい");
        ok(!d.tick(2000500, false), "戻った時から数える");
    }

    /** ◀ ▶（長押しの続けの数え方・どちらへ送るか・スマホの欄のカーソル）。 */
    static void caret() {
        eq(io.github.kobaaiapps.waai.core.Caret.PC, io.github.kobaaiapps.waai.core.Caret.target(true), "じかに打つ＝PC へ ← →");
        eq(io.github.kobaaiapps.waai.core.Caret.FIELD, io.github.kobaaiapps.waai.core.Caret.target(false), "じかに打たない＝電話の欄の中");
        eq("left", io.github.kobaaiapps.waai.core.Caret.key(-1), "◀＝left（矢印の釦と同じ名前）");
        eq("right", io.github.kobaaiapps.waai.core.Caret.key(1), "▶＝right");
        eq(0, io.github.kobaaiapps.waai.core.Caret.count(-1), "押す前は 0");
        eq(1, io.github.kobaaiapps.waai.core.Caret.count(0), "押した時に1回");
        eq(1, io.github.kobaaiapps.waai.core.Caret.count(io.github.kobaaiapps.waai.core.Caret.FIRST_MS - 1), "続けの始まりまでは1回");
        eq(2, io.github.kobaaiapps.waai.core.Caret.count(io.github.kobaaiapps.waai.core.Caret.FIRST_MS), "続けの始まりで2回目");
        eq(3, io.github.kobaaiapps.waai.core.Caret.count(io.github.kobaaiapps.waai.core.Caret.FIRST_MS + io.github.kobaaiapps.waai.core.Caret.EVERY_MS), "続けの間ごとに1回");
        eq(16, io.github.kobaaiapps.waai.core.Caret.count(1400), "1.4 秒押し続けて 16 回（400ms の後 70ms ごと）");
        for (int k = 0; k < 30; k++) {
            long at = io.github.kobaaiapps.waai.core.Caret.dueAt(k);
            eq(k + 1, io.github.kobaaiapps.waai.core.Caret.count(at), k + " 回目の時に数えが合う");
            if (k > 0) eq(k, io.github.kobaaiapps.waai.core.Caret.count(at - 1), k + " 回目の直前はまだ");
        }
        String s = "abc";
        eq(2, io.github.kobaaiapps.waai.core.Caret.move(s, 3, 3, -1), "左へ1字");
        eq(0, io.github.kobaaiapps.waai.core.Caret.move(s, 0, 0, -1), "頭より左へは行かない");
        eq(3, io.github.kobaaiapps.waai.core.Caret.move(s, 3, 3, 1), "後ろより右へは行かない");
        eq(1, io.github.kobaaiapps.waai.core.Caret.move(s, 1, 3, -1), "選んだ範囲＝左の端へ畳む");
        eq(3, io.github.kobaaiapps.waai.core.Caret.move(s, 3, 1, 1), "選んだ範囲（逆向き）＝右の端へ畳む");
        eq(1, io.github.kobaaiapps.waai.core.Caret.move(s, -1, -1, 1), "カーソル無し（-1）は頭から");
        String em = "a😀b";   // a😀b
        eq(1, io.github.kobaaiapps.waai.core.Caret.move(em, 3, 3, -1), "絵文字は2つで1字（左）");
        eq(3, io.github.kobaaiapps.waai.core.Caret.move(em, 1, 1, 1), "絵文字は2つで1字（右）");
    }

    /** ⌫（消す先の選び方・欄で消す範囲）。 */
    static void erase() {
        eq(io.github.kobaaiapps.waai.core.Erase.FIELD, io.github.kobaaiapps.waai.core.Erase.target(3), "欄に送っていない字がある＝欄の字を消す");
        eq(io.github.kobaaiapps.waai.core.Erase.PC, io.github.kobaaiapps.waai.core.Erase.target(0), "欄が空＝PC へ Backspace");
        String s = "abc";
        eq("2,3", rng(s, 3, 3), "後ろで押す＝最後の1字");
        eq("0,1", rng(s, 1, 1), "カーソルの前の1字");
        eq("0,0", rng(s, 0, 0), "頭では何も消さない");
        eq("1,3", rng(s, 1, 3), "選んだ範囲を消す");
        eq("1,3", rng(s, 3, 1), "逆向きの範囲も同じ");
        eq("2,3", rng(s, -1, -1), "カーソル無しは最後の1字");
        eq("0,0", rng("", 0, 0), "空の欄は何も消さない");
        eq("0,0", rng("", -1, -1), "空でカーソル無しも何も消さない");
        String em = "a😀b";   // a😀b
        eq("1,3", rng(em, 3, 3), "絵文字は2つで1字");
        eq("3,4", rng(em, 9, 9), "外れたカーソルは後ろに寄せる＝最後の1字");
        eq("0,1", rng("\uDE00x", 1, 1), "対になっていない下の半分は1つで1字");
    }

    static String rng(String s, int a, int b) {
        int[] r = io.github.kobaaiapps.waai.core.Erase.range(s, a, b);
        return r[0] + "," + r[1];
    }

    /** 全面の上のバーの幅の割り振りと置き場（1段・2段・左右逆）に ⌫ が入る。 */
    static void bar() {
        final int F = io.github.kobaaiapps.waai.core.Bar.FIELD, T = io.github.kobaaiapps.waai.core.Bar.TOP, L = io.github.kobaaiapps.waai.core.Bar.LOW,
                E = io.github.kobaaiapps.waai.core.Bar.ENTER, C = io.github.kobaaiapps.waai.core.Bar.CE, G = io.github.kobaaiapps.waai.core.Bar.GONE;
        // 欄・🎤・◀・▶・⌫・⏎・Ctrl⏎（RemoteActivity の並び・密度 1・間 8・Ctrl⏎ の前 14）
        int[] kind = {F, T, L, L, L, E, C}, lp = {0, 52, 52, 52, 52, 76, 96}, gap = {8, 8, 8, 8, 8, 8, 14};
        final int BS = 4, RIGHT = 3, ENT = 5;
        int need = io.github.kobaaiapps.waai.core.Bar.needW(kind, lp, gap, 200);
        int[] noBs = kind.clone();
        noBs[BS] = G;
        eq(need - 8 - 52, io.github.kobaaiapps.waai.core.Bar.needW(noBs, lp, gap, 200), "⌫ の分（間＋幅）だけ1段に要る幅が増える");
        eq(200 + 8 * 5 + 14 + 52 * 4 + 76 + 96, need, "1段に要る幅");
        // 1段（横）
        int W = 900;
        int[] ws = io.github.kobaaiapps.waai.core.Bar.widths(W, false, kind, lp, gap, 88, 40, 48);
        eq(52, ws[BS], "1段＝⌫ は 52");
        eq(W - (need - 200), ws[0], "欄は残り");
        int[][] at = io.github.kobaaiapps.waai.core.Bar.place(W, 44, 8, false, false, kind, ws, gap);
        eq(at[RIGHT][0] + 52 + 8, at[BS][0], "⌫ は ▶ のすぐ右");
        eq(at[BS][0] + 52 + 8, at[ENT][0], "⏎ は ⌫ のすぐ右");
        eq(W, at[6][0] + at[6][2], "Ctrl⏎ が右の端");
        // 1段・左右逆＝鏡
        int[][] fl = io.github.kobaaiapps.waai.core.Bar.place(W, 44, 8, false, true, kind, ws, gap);
        for (int i = 0; i < kind.length; i++) eq(W - at[i][0] - at[i][2], fl[i][0], "左右逆は鏡 " + i);
        ok(fl[BS][0] < fl[RIGHT][0] && fl[ENT][0] < fl[BS][0], "左右逆＝⏎ ⌫ ▶ の順（鏡）");
        eq(W, fl[0][0] + fl[0][2], "左右逆＝欄が右の端");
        // 2段（縦のスマホ）: 下の段に ◀ ▶ ⌫ ⏎ Ctrl⏎ が横いっぱい
        W = 400;
        ws = io.github.kobaaiapps.waai.core.Bar.widths(W, true, kind, lp, gap, 88, 40, 48);
        at = io.github.kobaaiapps.waai.core.Bar.place(W, 96, 8, true, false, kind, ws, gap);
        eq(W - 60, ws[0], "2段の上＝欄と🎤");
        int sum = 0;
        for (int i = 2; i < kind.length; i++) {
            eq(44 + 8, at[i][1], "下の段 " + i);
            eq(44, at[i][3], "下の段の高さ " + i);
            sum += ws[i];
        }
        eq(W - 8 * 3 - 14, sum, "下の段は横いっぱい");
        eq(0, at[2][0], "◀ が下の段の左の端");
        eq(at[RIGHT][0] + ws[RIGHT] + 8, at[BS][0], "2段でも ⌫ は ▶ のすぐ右");
        eq(ws[2], ws[BS], "⌫ は ◀ と同じ幅");
        // 2段・足りない: Ctrl⏎ を 88 まで守り、◀ ▶ ⌫ を 40 まで・⏎ も縮める
        W = 300;
        ws = io.github.kobaaiapps.waai.core.Bar.widths(W, true, kind, lp, gap, 88, 40, 48);
        eq(88, ws[6], "足りない＝Ctrl⏎ は 88 を守る");
        eq(40, ws[BS], "⌫ も ◀ ▶ と同じく 40 まで");
        eq(40, ws[2], "◀ は 40");
        eq(54, ws[ENT], "⏎ は残り");
        eq(W - 8 * 3 - 14, ws[2] + ws[3] + ws[BS] + ws[ENT] + ws[6], "足りなくても横いっぱい");
        // 2段・左右逆＝下の段も鏡
        at = io.github.kobaaiapps.waai.core.Bar.place(W, 96, 8, true, false, kind, ws, gap);
        fl = io.github.kobaaiapps.waai.core.Bar.place(W, 96, 8, true, true, kind, ws, gap);
        for (int i = 0; i < kind.length; i++) eq(W - at[i][0] - at[i][2], fl[i][0], "2段の左右逆は鏡 " + i);
        // 全面でない＝◀ ▶ ⌫ は隠れる（幅 0・置かない）
        int[] off = {F, T, G, G, G, E, G};
        ws = io.github.kobaaiapps.waai.core.Bar.widths(300, false, off, lp, gap, 88, 40, 48);
        eq(0, ws[BS], "隠れた ⌫ は幅 0");
        ok(io.github.kobaaiapps.waai.core.Bar.place(300, 44, 8, false, false, off, ws, gap)[BS] == null, "隠れた ⌫ は置かない");
    }

    /** パッドの2本指の広げ／狭め＝映している別の端末の拡大（pinchOn の時だけ・スクロール・右・惰性を出さない）。 */
    static void pinchLink() {
        Rec rr = new Rec();
        io.github.kobaaiapps.waai.core.Gesture g = new io.github.kobaaiapps.waai.core.Gesture(rr);
        g.pinchOn = true;
        g.down(0, 0, 400, 500);
        g.down(10, 1, 600, 500);   // 間 200px
        for (int i = 1; i <= 10; i++) {   // 真ん中は動かさず、間を 200 → 400px へ
            g.move(10 + i * 20, 0, 400 - i * 10, 500);
            g.move(10 + i * 20, 1, 600 + i * 10, 500);
        }
        g.up(300, 0);
        g.up(300, 1);
        g.tick(2000);
        ok(Math.abs(rr.pz - 2f) < 0.05f, "間が 2 倍＝合わせて 2 倍（" + rr.pz + "）");
        ok(!rr.ev.contains("click r"), "広げた2本は右クリックにしない");
        eq(0, rr.sv, "広げている間はスクロールを出さない");
        // 入っていない時は今まで通り（拡大は出ない）
        rr = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(rr);
        g.down(0, 0, 400, 500);
        g.down(10, 1, 600, 500);
        for (int i = 1; i <= 10; i++) {
            g.move(10 + i * 20, 0, 400 - i * 10, 500);
            g.move(10 + i * 20, 1, 600 + i * 10, 500);
        }
        g.up(300, 0);
        g.up(300, 1);
        eq(1f, rr.pz, "pinchOn が偽なら拡大を出さない");
        // 2本で縦になぞる（間は変わらない）＝今まで通りのスクロール
        final Rec r2 = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r2);
        g.pinchOn = true;
        g.step = 50;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        for (int i = 1; i <= 10; i++) {
            g.move(10 + i * 50, 0, 100, 100 + i * 20);
            g.move(10 + i * 50, 1, 200, 100 + i * 20);
        }
        g.up(600, 0);
        g.up(600, 1);
        eq(4, r2.sv, "pinchOn でも間が変わらないなぞりはスクロール");
        // 倍率を貯めて 1% ごとの行に
        Screen.ZoomAcc za = new Screen.ZoomAcc();
        eq(null, za.add(1.006f), "0.6% は貯める");
        eq("zoom 1012", za.add(1.006f), "合わせて 1% を越えたら送る");
        eq(null, za.add(Float.NaN), "形の違う倍率は捨てる");
        eq("zoom 4000", za.add(100f), "1 行は 4 倍まで（残りは貯めに残る）");
        ok(za.add(1f) != null, "貯めの残りは次の回に送る");
        eq(500, Screen.zoomArg("zoom", "500"), "zoom の値");
        eq(-1, Screen.zoomArg("zoom", "100"), "zoom の下限より小さい");
        eq(-1, Screen.zoomArg("zoom", "x1"), "数でない");
        eq(3, Screen.zoomArg("peers", "3"), "peers の値");
        eq(-1, Screen.zoomArg("peers", "100"), "peers の上限より大きい");
    }

    static void gesture() {
        pinchLink();
        io.github.kobaaiapps.waai.core.Gesture g;
        Rec r;
        // 1本でなぞる＝カーソル（クリックは出ない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.move(20, 0, 130, 90);
        g.move(40, 0, 160, 80);
        g.up(60, 0);
        g.tick(1000);
        eq("[move]", r.ev.toString(), "なぞる＝カーソルだけ");
        eq(60, r.mx, "X の量");
        eq(-20, r.my, "Y の量");
        // 1本で叩く＝左クリック（2回目を待ってから）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.move(50, 0, 103, 101);
        g.up(100, 0);
        g.tick(200);
        eq("[move]", r.ev.toString(), "叩いてすぐはまだ出さない（2回叩いてなぞるかも）");
        g.tick(400);
        ok(r.ev.contains("click l") && !r.ev.contains("click r"), "叩く＝左クリック");
        // 長く押しただけ・大きく動かした＝クリックにしない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 0, 0);
        g.up(800, 0);
        g.tick(2000);
        ok(!r.ev.contains("click l"), "長押しはクリックにしない");
        // 2本で叩く＝右クリック（カーソルもスクロールも出ない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.down(30, 1, 200, 100);
        g.up(120, 1);
        g.up(140, 0);
        g.tick(1000);
        eq("[click r]", r.ev.toString(), "2本で叩く＝右クリックだけ");
        // 2本で上下左右になぞる＝縦と横のスクロール（中身が指に付いて動く）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.step = 50;
        g.down(0, 0, 100, 100);
        g.down(10, 1, 200, 100);
        for (int i = 1; i <= 10; i++) {   // 2本とも下へ 20px ずつ＝真ん中が 200px 下へ
            g.move(10 + i * 50, 0, 100, 100 + i * 20);
            g.move(10 + i * 50, 1, 200, 100 + i * 20);
        }
        g.up(600, 0);
        g.up(600, 1);
        g.tick(2000);
        ok(!r.ev.contains("move"), "2本の間はカーソルを動かさない");
        ok(!r.ev.contains("click r") && !r.ev.contains("click l"), "なぞった2本はクリックにしない");
        eq(4, r.sv, "指を 200px 下へ＝上へ 4 目盛り（50px で1）");
        eq(0, r.sh, "縦だけなら横は 0");
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.step = 50;
        g.reverse = true;
        g.down(0, 0, 300, 100);
        g.down(10, 1, 400, 100);
        for (int i = 1; i <= 5; i++) {   // 2本とも左へ 30px ずつ＝真ん中が 150px 左へ
            g.move(10 + i * 80, 0, 300 - i * 30, 100);
            g.move(10 + i * 80, 1, 400 - i * 30, 100);
        }
        g.up(600, 0);
        g.up(600, 1);
        eq(-3, r.sh, "向きを反転すると左へなぞる＝左へ 3 目盛り");
        // 惰性（控えめ）: 速く払って離すと少しだけ続く
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.step = 50;
        g.down(0, 0, 100, 100);
        g.down(5, 1, 200, 100);
        for (int i = 1; i <= 5; i++) {
            g.move(5 + i * 10, 0, 100, 100 + i * 40);
            g.move(5 + i * 10, 1, 200, 100 + i * 40);
        }
        g.up(60, 0);
        g.up(60, 1);
        int before = r.sv;
        for (long t = 76; t <= 600; t += 16) g.tick(t);
        ok(r.sv > before, "速く払うと少し続く");
        ok(r.sv - before <= 12, "惰性は控えめ（" + (r.sv - before) + " 目盛り）");
        // 2回叩いてそのままなぞる＝ドラッグ（離すと離す）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.down(200, 0, 100, 100);
        g.move(250, 0, 160, 100);
        g.move(300, 0, 220, 130);
        g.up(400, 0);
        g.tick(2000);
        eq("[down, move, up]", r.ev.toString(), "ドラッグ＝押す・動かす・離す（クリックは出さない）");
        eq(120, r.mx, "ドラッグの量");
        // 2回叩くだけ＝ダブルクリック
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.down(180, 0, 100, 100);
        g.up(250, 0);
        g.tick(2000);
        eq("[click l, click l]", r.ev.toString(), "2回叩く＝ダブルクリック");
        // ゆっくり2回＝クリック2回（ドラッグにしない）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.tick(400);
        g.down(600, 0, 100, 100);
        g.move(650, 0, 200, 100);
        g.up(700, 0);
        g.tick(2000);
        ok(!r.ev.contains("down"), "間が空けばドラッグにしない");
        // ドラッグ中に取り消し（画面を離れた・並べ替え・向き）＝必ず離す
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.down(200, 0, 100, 100);
        g.move(260, 0, 200, 100);
        g.cancel();
        g.tick(2000);
        eq("[down, move, up]", r.ev.toString(), "取り消しでも離す");
        // ドラッグ中に2本目が来て、元の指が先に離れても、全部離れた時に離す
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.down(200, 0, 100, 100);
        g.move(260, 0, 200, 100);
        g.down(270, 1, 300, 300);
        g.up(300, 0);
        g.move(320, 1, 400, 400);
        ok(!r.ev.contains("up"), "まだ指がある間は押したまま");
        g.up(400, 1);
        eq("up", r.ev.get(r.ev.size() - 1), "全部離れたら離す（離し忘れなし）");
        // 2: ドラッグ中に2本目を置いて動かし、2本目を離しても跳ねない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.up(80, 0);
        g.down(200, 0, 100, 100);
        g.move(260, 0, 140, 100);        // ドラッグ（40 動く）
        g.down(270, 1, 300, 300);
        for (int i = 1; i <= 10; i++) {
            g.move(270 + i * 10, 0, 140 + i * 25, 100);
            g.move(270 + i * 10, 1, 300 + i * 25, 300);
        }
        g.up(400, 1);
        int mx0 = r.mx;
        g.move(420, 0, 395, 100);         // 1本に戻って 5 だけ動かす
        eq(mx0 + 5, r.mx, "1本に戻った時、止まっていた間の分が跳ねない");
        g.up(450, 0);
        eq("up", r.ev.get(r.ev.size() - 1), "離すと離す");
        // 2本→1本になったらカーソルが跳ねない・クリックも出ない
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.down(10, 1, 300, 100);
        g.move(100, 0, 100, 300);
        g.move(100, 1, 300, 300);
        g.up(500, 1);
        g.move(550, 0, 600, 900);
        g.up(600, 0);
        g.tick(2000);
        ok(!r.ev.contains("move") && !r.ev.contains("click l") && !r.ev.contains("click r"), "本数が減っても跳ねない・誤クリックなし");
        // 1本でなぞっている途中に2本目＝そこからスクロール（カーソルは止まる）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.down(0, 0, 100, 100);
        g.move(50, 0, 150, 100);
        int mxBefore = r.mx;
        g.down(60, 1, 300, 100);
        g.move(100, 0, 150, 300);
        g.move(100, 1, 300, 300);
        eq(mxBefore, r.mx, "2本目が来たらカーソルは動かない");
        ok(r.sv > 0, "2本目からはスクロール");
        g.up(200, 0);
        g.up(200, 1);
        // 叩くを切れば叩いてもクリックにならない（2本も）
        r = new Rec();
        g = new io.github.kobaaiapps.waai.core.Gesture(r);
        g.taps = false;
        g.down(0, 0, 100, 100);
        g.up(50, 0);
        g.down(100, 0, 100, 100);
        g.down(110, 1, 200, 100);
        g.up(150, 1);
        g.up(160, 0);
        g.tick(2000);
        eq("[]", r.ev.toString(), "叩くを切ればクリックなし");
    }

    // ---- 道の選び方

    static Router.Status st(boolean up, boolean wifiOk, boolean btOk) {
        Router.Status s = new Router.Status();
        s.up = up;
        s.wifiOk = wifiOk;
        s.btOk = btOk;
        s.lastTouch = -100000;
        return s;
    }

    static void router() {
        Router r = new Router();
        long t = 0;
        eq(Out.Route.USB, r.decide(t, Router.Mode.AUTO, st(false, true, true)), "最初は USB");
        // USB がつながらない → 5 秒で Wi-Fi
        eq(Out.Route.USB, r.decide(t + 4000, Router.Mode.AUTO, st(false, true, true)), "5 秒までは待つ");
        eq(Out.Route.WIFI, r.decide(t + 5000, Router.Mode.AUTO, st(false, true, true)), "USB → Wi-Fi");
        // Wi-Fi もだめ → Bluetooth
        eq(Out.Route.WIFI, r.decide(t + 10999, Router.Mode.AUTO, st(false, true, true)), "Wi-Fi は 6 秒まで待つ（つなぎ＋TLS の時間切れより長く）");
        eq(Out.Route.BT, r.decide(t + 11000, Router.Mode.AUTO, st(false, true, true)), "Wi-Fi → Bluetooth");
        // Bluetooth でつながった・Wi-Fi が届くようになった → でも行き来から 10 秒は戻さない
        eq(Out.Route.BT, r.decide(t + 12000, Router.Mode.AUTO, st(true, true, true)), "つながった");
        ok(r.why().contains("Wi-Fi は網が替わるまで"), "Wi-Fi で一度もつながらずに Bluetooth へ降りた＝しばらく飛ばす（" + r.why() + "）");
        // 締め出しの間は Wi-Fi へ戻らない（網が替わる・試しで届けば解く）
        Router.Status s = st(true, true, true);
        eq(Out.Route.BT, r.decide(t + 25000, Router.Mode.AUTO, s), "届かなかった Wi-Fi へは戻らない");
        s.wifiGen = 1;   // 網が替わった（スマホの Wi-Fi が入り直した等）
        s.wifiProbe = true;
        eq(Out.Route.WIFI, r.decide(t + 25001, Router.Mode.AUTO, s), "網が替わって届けば Wi-Fi をまた試す");
        // 試しで届いた＝PC の口が開いた＝締め出しを解く
        Router rb = new Router();
        rb.decide(0, Router.Mode.AUTO, st(false, true, true));
        rb.decide(5000, Router.Mode.AUTO, st(false, true, true));
        rb.decide(11000, Router.Mode.AUTO, st(false, true, true));
        eq(Out.Route.BT, rb.decide(12000, Router.Mode.AUTO, st(true, true, true)), "Bluetooth");
        ok(rb.wifiBad(13000, st(true, true, true)), "締め出し中");
        Router.Status s2 = st(true, true, true);
        s2.wifiProbe = true;
        eq(Out.Route.WIFI, rb.decide(30000, Router.Mode.AUTO, s2), "試しで届けば締め出しを解いて Wi-Fi へ");
        // Bluetooth が無い時は締め出さない（どこにもつながらない 10 分にしない）
        Router rn = new Router();
        rn.decide(0, Router.Mode.AUTO, st(false, true, false));
        rn.decide(5000, Router.Mode.AUTO, st(false, true, false));
        eq(Out.Route.USB, rn.decide(11000, Router.Mode.AUTO, st(false, true, false)), "Wi-Fi がだめで Bluetooth も無い＝USB で待つ");
        ok(!rn.wifiBad(11001, st(false, true, false)), "その時は Wi-Fi を締め出さない");
        Router.Status s3 = st(false, true, false);
        s3.wifiProbe = true;
        eq(Out.Route.WIFI, rn.decide(12000, Router.Mode.AUTO, s3), "USB で待つ間も、Wi-Fi に届けばすぐ Wi-Fi へ");
        // 網の道の候補が 3 つなら、候補を一巡（3×6 秒）するまで見切らない
        Router r5 = new Router();
        r5.decide(0, Router.Mode.AUTO, st(false, true, true));
        Router.Status n3 = st(false, true, true);
        n3.netCount = 3;
        eq(Out.Route.WIFI, r5.decide(5000, Router.Mode.AUTO, n3), "USB → 網の道");
        eq(Out.Route.WIFI, r5.decide(5000 + 3 * Router.WIFI_FAIL_MS - 1, Router.Mode.AUTO, n3), "候補を一巡するまで待つ");
        eq(Out.Route.BT, r5.decide(5000 + 3 * Router.WIFI_FAIL_MS, Router.Mode.AUTO, n3), "一巡してもだめなら Bluetooth");
        // 切れている道は、触っていても・押したままでも次へ
        //（押したままは切断で PC が離している）。Wi-Fi は 3 秒で見切る。
        Router r2 = new Router();
        r2.decide(0, Router.Mode.AUTO, st(false, false, false));
        Router.Status busy = st(false, true, true);
        busy.lastTouch = 9000;
        busy.held = true;
        eq(Out.Route.WIFI, r2.decide(10000, Router.Mode.AUTO, busy), "USB が切れていれば触っていても Wi-Fi へ");
        eq(Out.Route.WIFI, r2.decide(15999, Router.Mode.AUTO, busy), "Wi-Fi は 6 秒まで待つ");
        eq(Out.Route.BT, r2.decide(16000, Router.Mode.AUTO, busy), "Wi-Fi が 6 秒つながらなければ Bluetooth（触っていても）");
        ok(r2.why().startsWith("Wi-Fi → Bluetooth"), "訳（" + r2.why() + "）");
        // つながっている時の上への切り替えは、今までどおり触っていない時だけ
        Router.Status u = st(true, true, false);
        u.usbProbe = true;
        u.lastTouch = 17000;
        eq(Out.Route.BT, r2.decide(18000, Router.Mode.AUTO, u), "つながっている時は触っている間は上へ移らない");
        u.lastTouch = -100000;
        eq(Out.Route.USB, r2.decide(19000, Router.Mode.AUTO, u), "USB が届けば USB へ");
        // 使えない道は飛ばす（Bluetooth なし・Wi-Fi なし＝USB のまま待つ）
        Router r3 = new Router();
        r3.decide(0, Router.Mode.AUTO, st(false, false, false));
        eq(Out.Route.USB, r3.decide(60000, Router.Mode.AUTO, st(false, false, false)), "ほかに道が無ければ USB で待つ");
        // 固定
        Router r4 = new Router();
        eq(Out.Route.BT, r4.decide(0, Router.Mode.BT, st(false, true, true)), "Bluetooth に固定");
        eq(Out.Route.BT, r4.decide(60000, Router.Mode.BT, st(false, true, true)), "固定ならつながらなくても動かない");
        Router.Status fb = st(true, true, true);
        fb.lastTouch = 59000;
        eq(Out.Route.BT, r4.decide(60000, Router.Mode.WIFI, fb), "固定を変えても触っている間は待つ");
        fb.lastTouch = 0;
        eq(Out.Route.WIFI, r4.decide(60000, Router.Mode.WIFI, fb), "固定を変えたら移る");
    }

    // ---- 並び

    static void layout() {
        float dens = 2.6f;   // スマホ（416dpi）
        float[][] sizes = {{360, 640}, {469, 960}, {640, 360}, {960, 445}, {411, 780}, {800, 360}};
        for (float[] sz : sizes) {
            boolean land = sz[0] > sz[1];
            Layout l = Layout.defaults(land);
            eq(null, l.check(sz[0] * dens, sz[1] * dens, dens), "最初の並びがよい " + sz[0] + "×" + sz[1] + "dp");
        }
        float w = 469 * dens, h = 960 * dens;
        // 1.9: 縦の最初の並びもパネルが下＝パネルと帯はほかの全部より下
        Layout pv0 = Layout.defaults(false);
        for (Layout.Item it : pv0.all()) {
            if (it.id.equals("pad") || it.id.equals("strip")) continue;
            ok(it.y + it.h <= pv0.get("pad").y, it.id + " は板より上");
        }
        eq(pv0.rows, pv0.get("pad").y + pv0.get("pad").h, "板は下の端まで");
        // 1.9: クリックのボタンをしまう（縦＝パネルが上へ広がる・横＝パネルはもう縦いっぱい＝残りのキーが高くなる）
        for (boolean ld : new boolean[]{false, true}) {
            float ww = ld ? 960 * dens : w, hh = ld ? 445 * dens : h;
            Layout c = Layout.defaults(ld);
            Layout before = c.copy();
            ok(!c.clicksHidden(), "最初はクリックのボタンが出ている");
            c.hideClicks(ww, hh, dens);
            ok(c.clicksHidden(), "しまった " + (ld ? "横" : "縦"));
            eq(null, c.check(ww, hh, dens), "しまった後もよい並び " + (ld ? "横" : "縦"));
            ok(c.get("enter").shown && c.get("tab").shown && c.get("text").shown, "Enter・Tab・文字の欄は残す");
            if (!ld) ok(c.get("pad").h > before.get("pad").h, "縦は板が広がる（" + before.get("pad").h + "→" + c.get("pad").h + "）");
            else ok(c.get("enter").h > before.get("enter").h, "横はキーが高くなる（" + before.get("enter").h + "→" + c.get("enter").h + "）");
            eq(box(before.get(Layout.GEAR)), box(c.get(Layout.GEAR)), "⚙ は動かさない");
        }
        Layout p = Layout.defaults(false);
        // 保存と読み戻し
        ok(p.move("left", p.get("left").x, p.get("left").y, w, h, dens), "同じ場所へは動かせる");
        p.hide("zenkaku");
        String saved = p.save();
        Layout back = Layout.load(saved, false);
        eq(saved, back.save(), "保存と読み戻しで同じ");
        ok(!back.get("zenkaku").shown, "隠したのも覚える");
        // 縦と横は別（マス目の数が違う）
        Layout land = Layout.defaults(true);
        ok(!land.save().equals(Layout.defaults(false).save()), "縦と横は別の並び");
        eq(96, land.cols, "横は 96 列");
        eq(96, p.rows, "縦は 96 行");
        // 形が違う・欠けている → null（最初の並びに戻す）
        eq(null, Layout.load("v0|x", false), "形が違う");
        // 知らない部品・欠けた部品で並び全体を捨てない
        Layout unk = Layout.load(saved.replace("text:", "nope:"), false);
        ok(unk != null, "知らない部品（先の版の物）は飛ばして読む");
        ok(unk.missing.contains("text"), "名前の変わった部品は欠けた扱いで足す");
        eq(p.get("left").x + "," + p.get("left").y, unk.get("left").x + "," + unk.get("left").y, "ほかの部品の位置は保存のまま");
        // 1.9 までの保存（Ctrl が無い）を読む＝並びはそのまま・Ctrl は最初の並びの所が空いていれば出し、空いていなければ隠して足す
        Layout v19 = Layout.defaults(false);
        set(v19, "pad", 0, 37, 48, 59);   // 1.9 の人がパネルを広げていた
        v19.hide("strip");
        String s19 = v19.save();
        s19 = s19.replaceAll("ctrl:[^;]*;", "");
        Layout r19 = Layout.load(s19, false);
        ok(r19 != null && r19.missing.contains("ctrl"), "1.9 の保存は Ctrl が欠けている");
        List<List<String>> got19 = r19.addMissing(w, h, dens);
        eq(box(v19.get("pad")), box(r19.get("pad")), "板の位置と大きさはそのまま（既定に戻さない）");
        ok(!r19.get("strip").shown, "隠した物も隠したまま");
        eq(null, r19.check(w, h, dens), "足した後もよい並び");
        ok(got19.get(0).contains("ctrl") || got19.get(1).contains("ctrl"), "Ctrl は出したか隠したかのどちらか");
        // 最初の並びの Ctrl の場所がふさがっている（1.9 の最初の並び＝zenkaku が右端まで）＝隠して足す
        Layout full19 = Layout.defaults(false);
        set(full19, "zenkaku", 24, 19, 24, 8);   // Enter の段の右を埋める（以前の Shift・Ctrl の場所）
        full19.get("ctrl").shown = false;
        full19.get("shift").shown = false;
        Layout rf = Layout.load(full19.save().replaceAll("(ctrl|shift):[^;]*;", ""), false);
        List<List<String>> gf = rf.addMissing(w, h, dens);
        ok(gf.get(1).contains("ctrl") && !rf.get("ctrl").shown, "ふさがっていれば隠して足す（並べ替えの「隠した物」から出せる）");
        ok(gf.get(1).contains("shift") && !rf.get("shift").shown, "Shift も同じ");
        eq(null, rf.check(w, h, dens), "隠して足した後もよい並び");
        // 以前の最初の並びのまま（Shift が欠けている）＝新しい最初の並びへ移してよい・並べ替えていれば移さない
        for (boolean ld : new boolean[]{false, true}) {
            Layout d110 = Layout.defaults(ld);
            if (!ld) {
                set(d110, "enter", 0, 19, 9, 8);
                set(d110, "backspace", 10, 19, 10, 8);
                set(d110, "esc", 21, 19, 8, 8);
                set(d110, "zenkaku", 30, 19, 8, 8);
                set(d110, "ctrl", 39, 19, 9, 8);
            } else {
                set(d110, "enter", 0, 25, 8, 10);
                set(d110, "backspace", 9, 25, 8, 10);
                set(d110, "esc", 18, 25, 7, 10);
                set(d110, "zenkaku", 26, 25, 8, 10);
                set(d110, "ctrl", 35, 25, 7, 10);
            }
            Layout r110 = Layout.load(d110.save().replaceAll("shift:[^;]*;", ""), ld);
            ok(r110.missing.contains("shift"), "1.10 の保存は Shift が欠けている");
            ok(r110.isDefaults110(), "1.10 の最初の並びのまま（" + (ld ? "横" : "縦") + "）");
            Layout moved = Layout.load(d110.save().replaceAll("shift:[^;]*;", ""), ld);
            moved.get("enter").x += 0;
            moved.hide("esc");
            ok(!moved.isDefaults110(), "並べ替えていれば移さない（" + (ld ? "横" : "縦") + "）");
        }
        ok(Layout.defaults(true).check(96 * 8 * dens, 48 * 8 * dens, dens) == null, "横の新しい最初の並びはよい並び");
        eq(null, Layout.load("v2|nope:1,1,1,1,1;", false), "ほとんど読めない物は最初の並びへ");
        // 押しままの下限を 48dp に上げた＝前の版で狭くしてあれば読む時に広げる（並び全体を捨てない）
        Layout narrow = Layout.defaults(false);
        Layout.Item hd = narrow.get("hold");
        int needW = narrow.minW("hold", w, dens);
        Layout.Item rt = narrow.get("right");
        set(narrow, "right", rt.x + 2, rt.y, rt.w - 2, rt.h);   // 右を詰めて空きを作り、押ままを下限より狭く
        set(narrow, "hold", hd.x, hd.y, needW - 1, hd.h);
        ok(narrow.check(w, h, dens) != null, "下限より狭い（1.9 の時の並び）");
        ok(narrow.growToMin(w, h, dens), "広げた");
        eq(null, narrow.check(w, h, dens), "広げた後はよい並び");
        // 重なりは置かせない
        Layout q = Layout.defaults(false);
        Layout.Item right = q.get("right");
        ok(!q.move("left", right.x, right.y, w, h, dens), "重なる所へは動かせない");
        eq(0, q.get("left").x, "動かせなかった時は元のまま");
        // 画面の外へ出ない（マス目の外を頼んでも中へ寄せる）
        q.hide("pad");   // 1.9: 縦の最初の並びはパネルが下＝下の端を空ける
        q.hide("strip");
        ok(q.move("left", -10, 200, w, h, dens), "外を頼んでも中へ寄せる");
        eq(0, q.get("left").x, "左の端");
        eq(q.rows - q.get("left").h, q.get("left").y, "下の端");
        // 下限（パネルは小さくしすぎない・ボタンは押せる大きさ）
        Layout r = Layout.defaults(false);
        Layout.Item pad = r.get("pad");
        ok(!r.resize("pad", 3, pad.x + 3, pad.y + 3, w, h, dens), "板を下限より小さくできない");
        Layout.Item enter = r.get("enter");
        ok(!r.resize("enter", 3, enter.x + 1, enter.y + 1, w, h, dens), "ボタンを押せないほど小さくできない");
        ok(r.resize("pad", 3, pad.x + pad.w - 4, pad.y + pad.h - 4, w, h, dens), "下限までなら小さくできる");
        // ⚙ は隠せない・画面の外へ出せない
        ok(!r.hide(Layout.GEAR), "⚙ は隠せない");
        Layout bad = Layout.load(Layout.defaults(false).save().replace("gear:39,0,9,7,1", "gear:39,0,9,7,0"), false);
        eq("⚙ が隠れている", bad.check(w, h, dens), "⚙ が隠れた並びはだめ（読む時に最初へ戻す）");
        Layout out = Layout.load(Layout.defaults(false).save().replace("gear:39,0,9,7,1", "gear:44,0,9,7,1"), false);
        ok(out.check(w, h, dens) != null, "⚙ が画面の外の並びはだめ");
        // 画面の大きさが変わった時の当てはめ: 割合なので px は大きさに比べて同じ割合
        Layout d = Layout.defaults(false);
        int[] a = d.px("pad", 469 * dens, 960 * dens), b = d.px("pad", 938 * dens, 1920 * dens);
        ok(Math.abs(b[2] - 2 * a[2]) <= 2 && Math.abs(b[3] - 2 * a[3]) <= 2, "大きさが倍なら場所も倍");
        // 小さい画面へ持っていくと下限を割る並びはだめ（最初の並びに戻す）
        Layout tiny = Layout.defaults(false);
        Layout.Item tab = tiny.get("tab");
        ok(tiny.resize("tab", 3, tab.x + 5, tab.y + 5, w, h, dens), "大きい画面では小さくできる");
        ok(tiny.check(360 * dens, 640 * dens, dens) != null, "小さい画面では下限を割る＝だめ");
        // 出す: 元の場所が埋まっていれば空いている所へ
        Layout s = Layout.defaults(false);
        s.hide("esc");
        s.hide("ctrl");   // 縦の最初の並びは空きが無い＝Ctrl の所を空けておく
        Layout.Item bs = s.get("backspace");
        ok(s.resize("backspace", 1, bs.x + bs.w + 8, bs.y, w, h, dens), "消すを広げて esc の場所を取る");
        ok(s.show("esc", w, h, dens), "出す");
        eq(null, s.check(w, h, dens), "出した後も重なりなし");
        placeAndMirror(dens);
    }

    /** どかして置く（入れ替え）・左右を入れ替える。 */
    static void placeAndMirror(float dens) {
        float w = 960 * dens, h = 445 * dens;
        // 1.5: 横の最初の並びはパネルが右・ボタンが左
        Layout d0 = Layout.defaults(true);
        eq(d0.cols - d0.get("pad").w, d0.get("pad").x, "板は右の端");
        ok(d0.get("right").x + d0.get("right").w <= d0.get("strip").x, "ボタンは帯と板より左");
        ok(d0.get("left").x < d0.get("hold").x && d0.get("hold").x < d0.get("right").x, "左・押したまま・右の順は 1.4 と同じ");
        ok(d0.get("k_left").x < d0.get("k_up").x && d0.get("k_down").x < d0.get("k_right").x, "矢印の順も同じ");
        // 横: パネルを左へ＝左のボタンの塊が形を保ったまま右へ（逆）
        Layout l = Layout.defaults(true);
        Layout before = l.copy();
        eq(null, l.place("pad", 0, 0, w, h, dens), "板を左の端へ置ける");
        eq(0, l.get("pad").x, "板は左の端");
        eq(null, l.check(w, h, dens), "置いた後も重なりなし・下限・⚙ が出ている");
        for (Layout.Item it : l.all()) {
            Layout.Item b = before.get(it.id);
            eq(b.w + "x" + b.h, it.w + "x" + it.h, it.id + " の形（大きさ）は変わらない");
            eq(b.shown, it.shown, it.id + " は隠れない");
        }
        ok(l.get("left").x >= l.get("pad").x + l.get("pad").w, "左ボタンは板より右へ");
        eq(before.get("hold").x - before.get("left").x, l.get("hold").x - l.get("left").x, "塊の中の位置関係を保つ");
        eq(before.get("left").y, l.get("left").y, "高さも保つ");
        // 1つと1つ＝入れ替え（縦: Enter を Esc の所へ）
        float pw = 469 * dens, ph = 960 * dens;
        Layout p = Layout.defaults(false);
        Layout.Item en = p.get("enter").copyForTest(), es = p.get("esc").copyForTest();
        eq(null, p.place("enter", es.x, es.y, pw, ph, dens), "Enter を Esc の上で離す");
        eq(es.x + "," + es.y, p.get("enter").x + "," + p.get("enter").y, "Enter は Esc の所へ");
        eq(null, p.check(pw, ph, dens), "入れ替えた後も重なりなし");
        ok(!p.get("esc").hits(p.get("enter")), "Esc はどいた");
        eq(en.y, p.get("esc").y, "Esc は Enter の空けた行へ");
        // 3: 並べ替えではなぞる途中で動けた所まで動いてから離す＝空けた場所はなぞり始めた所
        Layout f = Layout.defaults(false);
        Layout.Item l0 = f.get("left").copyForTest(), r0 = f.get("right").copyForTest();
        ok(f.move("left", 1, l0.y, pw, ph, dens), "途中で1つ右へ動けた");
        ok(!f.move("left", 2, l0.y, pw, ph, dens), "その先は hold に重なって止まる");
        eq(null, f.place("left", r0.x, r0.y, l0.x, l0.y, pw, ph, dens), "right の上で離す");
        eq(l0.x, f.get("right").x, "right は始めた所（左の端）へ＝ちょうど入れ替え");
        eq(r0.x, f.get("left").x, "left は right の所へ");
        // どこにも入らない時だけ断り、何も変えない
        // 1.9: 縦の最初の並びが変わったので、断られる置き方を探して確かめる（どかす物の名前を返し、何も変えない）
        Layout full = Layout.defaults(false);
        String saved = full.save();
        String bad = null;
        for (Layout.Item it : full.all()) {
            for (int y = 0; y < full.rows && bad == null; y += 3) for (int x = 0; x < full.cols && bad == null; x += 3) {
                String got = full.place(it.id, x, y, pw, ph, dens);
                if (got != null && !got.equals(it.id)) bad = got;
                else if (got == null) full = Layout.defaults(false);   // 置けた＝元へ戻して続ける
            }
        }
        ok(bad != null, "どかす物が入らない置き方では、その物の名前を返す（" + bad + "）");
        eq(saved, full.save(), "断った時は何も変えない");
        eq("pad", Layout.defaults(false).place("pad", 0, 0, 10, 10, dens), "画面に入らない大きさは動かした物そのものの名前");
        // 左右を入れ替える＝パネル・帯・ボタンの3つの塊の順を逆にする（中の並びと形・塊の間の隙間は保つ・2回で元に戻る）
        Layout m = Layout.defaults(true);
        String orig = m.save();
        eq(null, m.swapSides(w, h, dens), "入れ替えられる");
        eq(0, m.get("pad").x, "最初の並びからの1回目は「板・帯・ボタン」＝板が左の端");
        eq(45, m.get("strip").x, "帯は板の隣（板と帯の間 1 も保つ）");
        eq(54, m.get("left").x, "ボタンは帯の隣（帯とボタンの間 1 も保つ）");
        eq(d0.get("hold").x - d0.get("left").x, m.get("hold").x - m.get("left").x, "ボタンの中の間は同じ");
        ok(m.get("left").x < m.get("hold").x && m.get("hold").x < m.get("right").x, "ボタンの順は逆にならない");
        eq(null, m.check(w, h, dens), "入れ替えても重なりなし");
        eq(null, m.swapSides(w, h, dens), "もう1回");
        eq(orig, m.save(), "もう1回で元に戻る");
        // 手順そのまま: 1.4 の横の並び（パネル・帯・ボタン）→ パネルを右へ置く → 入れ替え ×2 で、置いた後の並びに戻る
        Layout a4 = Layout.load(old12(true, "status:54,0,34,6,1"), true);
        ok(a4.fitStatus(w, h, dens), "1.4 の横の並びを読む");
        eq(null, a4.place("pad", a4.cols - a4.get("pad").w, 0, w, h, dens), "板を右の端へ");
        String placed = a4.save();
        eq(null, a4.swapSides(w, h, dens), "1回目");
        ok(!placed.equals(a4.save()), "1回目で変わる");
        eq(null, a4.swapSides(w, h, dens), "2回目");
        eq(placed, a4.save(), "2回で板を置いた後の並びに戻る（監査で戻らなかった手順）");
        // 縦の最初の並び（パネルが上・ボタンが下）は左右に分かれていない＝断って何も変えない
        Layout pv = Layout.defaults(false);
        String pvs = pv.save();
        ok(pv.swapSides(pw, ph, dens) != null, "縦は断る（訳を返す）");
        eq(pvs, pv.save(), "断った時は何も変えない");
        // 帯を隠した並び＝パネルとボタンの2つの塊で入れ替える
        Layout ms = Layout.defaults(true);
        ms.get("strip").shown = false;
        eq(null, ms.swapSides(w, h, dens), "帯を隠していても入れ替えられる");
        eq(0, ms.get("pad").x, "板が左へ");
        eq(null, ms.swapSides(w, h, dens), "もう1回");
        eq(Layout.defaults(true).get("pad").x, ms.get("pad").x, "2回で戻る（帯を隠していても）");
        // 帯をボタンの間（x の範囲がボタンの塊と重なる所）へ動かした並び＝左右に分かれていない＝断る
        Layout mb = Layout.defaults(true);
        for (String id : new String[]{"enter", "backspace", "esc", "zenkaku", "tab", "alttab", "k_left", "k_up", "k_down", "k_right"}) mb.hide(id);
        set(mb, "strip", 20, 25, 8, 23);   // 下の2段の跡（ボタンの塊の x の範囲の中）
        eq(null, mb.check(w, h, dens), "帯をボタンの間へ置いた並びは作れる");
        String mbs = mb.save();
        eq(null, mb.swapSides(w, h, dens), "x の範囲が重なる帯とボタンは1つの塊にまとめて入れ替える（査読 1.8 の2）");
        eq(0, mb.get("pad").x, "板が左へ");
        eq(null, mb.swapSides(w, h, dens), "もう1回");
        eq(mbs, mb.save(), "2回で元どおり");
        // パネルの下に帯を置いた並び（1.5〜1.7 は入れ替えられた）も入れ替えられる
        Layout pd = Layout.defaults(true);
        set(pd, "pad", 52, 0, 44, 30);
        set(pd, "strip", 52, 31, 44, 17);
        eq(null, pd.check(w, h, dens), "板の下に帯の並び");
        String pds = pd.save();
        eq(null, pd.swapSides(w, h, dens), "板と帯をまとめて入れ替える");
        eq(0, pd.get("pad").x, "板と帯が左へ");
        eq(0, pd.get("strip").x, "帯も板の下のまま左へ");
        eq(null, pd.swapSides(w, h, dens), "もう1回");
        eq(pds, pd.save(), "2回で元どおり");
        // 全部が重なって1つの塊なら断って何も変えない
        Layout one = Layout.defaults(false);
        String ones = one.save();
        ok(one.swapSides(pw, ph, dens) != null, "1つの塊しか無ければ断る");
        eq(ones, one.save(), "断った時は何も変えない");
        // place の「1つずつ空きへ」の道で置けた場合がある（全部の部品・マス目2つおきで探す）
        boolean oneByOne = false;
        for (boolean land2 : new boolean[]{false, true}) {
            float ww = land2 ? w : pw, hh2 = land2 ? h : ph;
            Layout base = Layout.defaults(land2);
            for (Layout.Item it : base.all()) {
                for (int y = 0; y < base.rows && !oneByOne; y += 2) for (int x = 0; x < base.cols && !oneByOne; x += 2) {
                    Layout t = base.copy();
                    if (t.place(it.id, x, y, ww, hh2, dens) == null && t.lastPlaceWay() == 1) {
                        oneByOne = true;
                        eq(null, t.check(ww, hh2, dens), "1つずつ置いた後もよい並び（" + it.id + " " + x + "," + y + "）");
                    }
                }
            }
        }
        ok(oneByOne, "1つずつ空きへ置いて成功する場合がある");

        // 様子は小さい丸＝⚙ と同じく隠せない・1.2 の大きな帯は丸の大きさへ縮める
        Layout sd = Layout.defaults(false);
        ok(!sd.hide(Layout.STATUS), "様子の丸は隠せない");
        Layout sh = Layout.load(sd.save().replace("status:0,0,9,7,1", "status:0,0,9,7,0"), false);
        eq("様子の丸が隠れている", sh.check(pw, ph, dens), "様子の丸が隠れた並びはだめ");
        // 1.2 の縦の最初の並び（v1・上のバー 41×7）を読む
        Layout old = Layout.load(old12(false, "status:0,0,41,7,1"), false);
        ok(old.old, "v1＝1.2 の並び");
        eq(null, old.check(pw, ph, dens), "1.2 の並びがそのまま読める");
        ok(old.fitStatus(pw, ph, dens), "丸へ移せる");
        eq("0,0,9,7", box(old.get("status")), "左上はそのまま・丸の大きさへ");
        eq(null, old.check(pw, ph, dens), "移した後もよい並び");
        ok(!old.old && old.save().startsWith("v2|"), "移したら v2（保存すれば2回目は無い＝知らせも1回）");
        // 1A: 1.2 で帯を最小の高さ（4段）まで縮めていた＝丸の下限まで広げる
        Layout thin = Layout.load(old12(false, "status:0,0,41,4,1"), false);
        ok(thin.fitStatus(pw, ph, dens), "細い帯も移せる");
        eq(null, thin.check(pw, ph, dens), "下限まで広げてよい並び（最初の並びに戻らない）");
        ok(thin.get("status").h >= thin.minH(Layout.STATUS, ph, dens), "丸の下限");
        // 1B: 様子を隠して、その場所にパネルを寄せていた＝近い空きへ
        Layout hid = Layout.load(old12(false, "status:0,0,41,7,0").replace("pad:0,8,38,48,1", "pad:0,0,38,48,1"), false);
        ok(hid.fitStatus(pw, ph, dens), "隠していた様子も出せる");
        eq(null, hid.check(pw, ph, dens), "板と重ならない所へ");
        eq("0,0,38,48", box(hid.get("pad")), "板は動かさない");
        // 1.3 で保存した並び（v2）は触らない（丸を大きくしていても縮めない・丸を本当に大きくして確かめる）
        Layout mine = Layout.defaults(true);
        mine.hide("text");
        set(mine, Layout.STATUS, 0, 0, 20, 6);   // 丸を 20×6 に大きくした（文字の欄の跡まで）
        eq(null, mine.check(w, h, dens), "大きくした丸の並びはよい並び");
        Layout back2 = Layout.load(mine.save(), true);
        ok(!back2.old && back2.fitStatus(w, h, dens), "v2 はそのまま読める");
        eq("0,0,20,6", box(back2.get(Layout.STATUS)), "v2 は丸を縮めない");
        // 横の 1.2 の並び
        Layout oldL = Layout.load(old12(true, "status:54,0,34,6,1"), true);
        ok(oldL.fitStatus(w, h, dens), "横も移せる");
        eq(7, oldL.get("status").w, "横も丸の大きさへ");
        eq(null, oldL.check(w, h, dens), "横もよい並び");
        for (float[] sz : new float[][]{{360, 640}, {640, 360}}) {   // 一番小さい画面でも丸と ⚙ が下限を満たす
            boolean ld = sz[0] > sz[1];
            Layout dl = Layout.defaults(ld);
            eq(dl.minW(Layout.STATUS, sz[0] * dens, dens) <= dl.get(Layout.STATUS).w, true, "丸の幅の下限 " + sz[0]);
            eq(dl.minH(Layout.STATUS, sz[1] * dens, dens) <= dl.get(Layout.STATUS).h, true, "丸の高さの下限 " + sz[0]);
        }
    }

    static String box(Layout.Item i) {
        return i.x + "," + i.y + "," + i.w + "," + i.h;
    }

    /** 1.2 の最初の並び（v1）の文字列。status だけ差し替え。 */
    static String old12(boolean land, String status) {
        String s = land
                ? "v1|" + status + ";gear:89,0,7,6,1;pad:0,0,44,48,1;strip:45,0,8,48,1;left:54,7,13,12,1;hold:68,7,14,12,1;right:83,7,13,12,1;"
                + "enter:54,20,10,8,1;backspace:65,20,10,8,1;esc:76,20,9,8,1;zenkaku:86,20,10,8,1;tab:54,29,6,8,1;alttab:61,29,6,8,1;"
                + "k_left:68,29,6,8,1;k_up:75,29,6,8,1;k_down:82,29,6,8,1;k_right:89,29,7,8,1;text:54,38,42,10,1;"
                : "v1|" + status + ";gear:42,0,6,7,1;pad:0,8,38,48,1;strip:39,8,9,48,1;left:0,57,15,10,1;hold:16,57,16,10,1;right:33,57,15,10,1;"
                + "enter:0,68,11,8,1;backspace:12,68,12,8,1;esc:25,68,11,8,1;zenkaku:37,68,11,8,1;tab:0,77,7,8,1;alttab:8,77,7,8,1;"
                + "k_left:16,77,7,8,1;k_up:24,77,7,8,1;k_down:32,77,7,8,1;k_right:40,77,8,8,1;text:0,86,48,10,1;";
        return s;
    }

    static void set(Layout l, String id, int x, int y, int w, int h) {
        Layout.Item i = l.get(id);
        i.x = x;
        i.y = y;
        i.w = w;
        i.h = h;
    }

    // ---- Python の TLS サーバー（test/tls_peer.py）

    // ---- 画面を映す

    static void near(float want, float got, String what) {
        ok(Math.abs(want - got) < 0.01f, what + ": want " + want + " got " + got);
    }

    static void screen() {
        screenLatest();
        // 行の形
        eq("view 0 app 80 1600", Screen.view(0, "app", Screen.DEFAULT_Q), "view の行（1.23: 既定は細かい・1600px）");
        eq("view 5 full 45 960", Screen.view(5, "full", 0), "軽い");
        eq("view 5 app 82 2240", Screen.view(5, "x", 9), "知らない範囲は Claude の窓・段は端へ寄せる（最高）");
        eq("view 5 app 80 1600", Screen.view(5, "app", 2), "細かい");
        ok(Screen.nextQ(0) == 1 && Screen.nextQ(2) == 3 && Screen.nextQ(3) == 0 && Screen.nextQ(-5) == 1, "長押しで次の段・最高の次は軽い");
        ok(Screen.QUALITY[Screen.QUALITY.length - 1][1] <= 2560, "最高でも PC の受け口の上限 2560px 以内");
        eq("view 3 off 0 0", Screen.viewOff(3), "止める");
        eq("tap 7 10 20 r", Screen.tap(7, 10, 20, 'r'), "tap の行");
        eq("tap 7 10 20 l", Screen.tap(7, 10, 20, 'x'), "右でなければ左");
        Screen.Frame f = Screen.frame("frame 12 1280 720 " + Base64.getEncoder().encodeToString(new byte[]{(byte) 0xff, (byte) 0xd8, 1}));
        ok(f != null && f.id == 12 && f.w == 1280 && f.h == 720 && f.jpeg.length == 3, "絵の行");
        for (String bad : new String[]{"frame 1 0 720 AAAA", "frame 1 99999 720 AAAA", "frame x 10 10 AAAA", "frame 1 10 10", "frame 1 10 10 !!!",
                "frame 1 10 10 ", "frame 1 5000 10 AAAA"}) {
            eq(null, Screen.frame(bad), "形の違う絵の行は捨てる: " + bad);
        }
        Object[] t = Screen.tapped("tapped 7 moved");
        eq(7L, t[0], "tapped の番号");
        eq("moved", t[1], "tapped の訳");
        eq(null, Screen.tapped("tapped 7 boom"), "知らない訳は捨てる");
        eq("busy", Screen.tapped("tapped 7 busy")[1], "1.24: 札の係の間の叩き＝busy");
        ok(Screen.tappedNote("busy") != null && Choice.say("slow", "はい").contains("やめ"), "1.24: busy・slow の札");
        ok(Screen.tappedNote("moved") != null && Screen.tappedNote("ok") == null && Screen.tappedNote("out") == null, "札は押さなかった時だけ");

        // 収める・位置の直し（パネル 1000×500・画像 1280×720 → 高さで収まる・左右に余白）
        Screen.View v = new Screen.View();
        v.size(1000, 500);
        v.image(1280, 720);
        float s = v.scale();
        near(500f / 720, s, "高さで収める");
        float[] d = v.dst();
        near((1000 - 1280 * s) / 2, d[0], "左右の真ん中");
        near(0, d[1], "上は 0");
        int[] c = v.toImage(500, 250);
        eq("640,360", c[0] + "," + c[1], "真ん中は絵の真ん中");
        eq(null, v.toImage(d[0] - 1, 250), "左の余白は押さない");
        eq(null, v.toImage(d[2] + 1, 250), "右の余白は押さない");
        c = v.toImage(d[0] + 0.1f, 0.1f);
        eq("0,0", c[0] + "," + c[1], "左上の隅");
        c = v.toImage(d[2] - 0.1f, 499.9f);
        eq("1279,719", c[0] + "," + c[1], "右下の隅（外へ出ない）");
        // 拡大: 2本の真ん中の下の点は動かない
        int[] before = v.toImage(700, 100);
        v.pinch(700, 100, 700, 100, 2f);
        near(2f, v.zoom, "2 倍");
        int[] after = v.toImage(700, 100);
        ok(Math.abs(before[0] - after[0]) <= 1 && Math.abs(before[1] - after[1]) <= 1, "指の下の点は同じ: " + before[0] + "," + before[1] + " → " + after[0] + "," + after[1]);
        // 動かす: 指の下の点が付いてくる
        int[] p0 = v.toImage(500, 250);
        v.pinch(500, 250, 400, 200, 1f);
        int[] p1 = v.toImage(400, 200);
        ok(Math.abs(p0[0] - p1[0]) <= 1 && Math.abs(p0[1] - p1[1]) <= 1, "動かした先の指の下に同じ点");
        // 端より先へは動かさない（拡大していれば余白を出さない）
        v.pinch(500, 250, 5000, 5000, 1f);
        d = v.dst();
        ok(d[0] <= 0.01f && d[1] <= 0.01f && d[2] >= 999.99f && d[3] >= 499.99f, "拡大中は板の中に余白を出さない");
        v.pinch(500, 250, 500, 250, 100f);
        near(Screen.MAX_ZOOM, v.zoom, "拡大の上限");
        v.pinch(500, 250, 500, 250, 0.0001f);
        near(1f, v.zoom, "収めた大きさより小さくしない");
        d = v.dst();
        near((1000 - 1280 * v.scale()) / 2, d[0], "元の大きさに戻ると真ん中");
        v.pinch(500, 250, 500, 250, Float.NaN);
        near(1f, v.zoom, "おかしな倍率は無視");
        v.pinch(500, 250, 500, 250, 3f);
        v.image(1280, 720);
        near(3f, v.zoom, "同じ大きさの絵では拡大を保つ");
        // 同じ範囲を別の大きさで撮った画像（拡大で PC が大きく撮り直した・仕上げの1枚は原寸）は拡大と位置を保つ
        v.pinch(500, 250, 380, 160, 1f);   // 真ん中から外す
        float[] d0 = v.dst();
        int[] q0 = v.toImage(600, 300);
        v.image(1600, 900);
        near(3f, v.zoom, "比が同じ絵（大きさだけ違う）は拡大を保つ");
        float[] d1 = v.dst();
        ok(Math.abs(d0[0] - d1[0]) < 1 && Math.abs(d0[1] - d1[1]) < 1 && Math.abs(d0[2] - d1[2]) < 1 && Math.abs(d0[3] - d1[3]) < 1,
                "板の上の絵の所は同じ: " + Arrays.toString(d0) + " → " + Arrays.toString(d1));
        int[] q1 = v.toImage(600, 300);
        ok(Math.abs(q1[0] - q0[0] * 1.25) <= 1.5 && Math.abs(q1[1] - q0[1] * 1.25) <= 1.5, "指の下の点は同じ所（大きさの比で）: " + q0[0] + "," + q0[1] + " → " + q1[0] + "," + q1[1]);
        v.image(1601, 901);   // 丸めの 1px
        near(3f, v.zoom, "1px の丸めの違いは同じ範囲");
        v.image(1280, 1024);
        near(1f, v.zoom, "比が違う絵（違う範囲・窓の形が替わった）は元の大きさ");
        ok(Screen.View.sameRegion(852, 960, 2560, 2880), "偶数に丸めた動画（852×960）と原寸の仕上げ（2560×2880）は同じ範囲");
        ok(Screen.View.sameRegion(1600, 1000, 1601, 1001) && !Screen.View.sameRegion(1600, 1000, 1600, 1100), "比の見分け");
        ok(!Screen.View.sameRegion(0, 0, 1600, 900) && !Screen.View.sameRegion(1920, 1080, 1080, 1920), "無い絵・縦横が替わった");
        // 仕上げの1枚の間引き（スマホで占める点の 2 倍以上ある間は半分に開く）
        eq(1, Screen.stillSample(2560, 1664), "16:9 を ZenFone 5 の横で（1664 点）＝そのまま");
        eq(2, Screen.stillSample(2880, 960), "縦長の画面を小さく映す（960 点）＝半分");
        eq(1, Screen.stillSample(2880, 1472), "拡大すると細かく");
        eq(8, Screen.stillSample(16000, 100), "間引きは 8 まで");
        eq(1, Screen.stillSample(2880, 0), "点を知らなければそのまま");
        Screen.View empty = new Screen.View();
        empty.size(100, 100);
        eq(null, empty.toImage(50, 50), "絵が無ければ押さない");

        // 触り
        final List<String> ev = new ArrayList<>();
        Screen.View gv = new Screen.View();
        gv.size(1000, 500);
        gv.image(1280, 720);
        Screen.Gest g = new Screen.Gest(gv, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                ev.add(b + "@" + (int) x + "," + (int) y);
            }

            public void scroll(int vv, int hh) {
                ev.add("s" + vv + "," + hh);
            }

            public void viewChanged() {
                if (ev.isEmpty() || !ev.get(ev.size() - 1).equals("v")) ev.add("v");
            }
        });
        g.smooth = false;   // ならしの前の並びを確かめる（ならしは smoothTest）
        g.slop = 10;
        g.step = 60;
        g.down(0, 1, 100, 100);
        g.move(50, 1, 104, 103);
        g.up(120, 1);
        eq("[l@100,100]", ev.toString(), "叩く＝左（着いた所）");
        ev.clear();
        g.down(1000, 1, 100, 100);
        g.tick(1300);
        eq("[]", ev.toString(), "500ms より前は何も");
        g.tick(1500);
        g.up(1600, 1);
        eq("[r@100,100]", ev.toString(), "長押し＝右（離しても左は出ない）");
        ev.clear();
        g.down(2000, 1, 100, 100);
        g.move(2010, 1, 100, 130);   // slop を超えた＝スクロールへ（ここではまだ出さない）
        g.move(2020, 1, 100, 190);   // 下へ 60px ＝ 1段上へ
        g.move(2030, 1, 160, 190);   // 右へ 60px ＝ 1段左へ
        g.tick(2600);
        g.up(2700, 1);
        eq("[s120,0, s0,-120]", ev.toString(), "なぞる＝スクロール（中身が指に付く）・長押し・叩きにならない");
        ev.clear();
        g.reverse = true;
        g.down(3000, 1, 100, 100);
        g.move(3010, 1, 100, 130);
        g.move(3020, 1, 100, 190);
        g.up(3030, 1);
        eq("[s-120,0]", ev.toString(), "向きを逆に");
        g.reverse = false;
        ev.clear();
        g.down(4000, 1, 400, 250);
        g.down(4010, 2, 600, 250);
        g.move(4020, 1, 300, 250);
        g.move(4020, 2, 700, 250);   // 2本の間が 200 → 400 ＝ 2 倍
        g.up(4030, 2);
        g.up(4040, 1);
        g.allUp(4040, 1);
        g.tick(5000);
        ok(!ev.contains("l@400,250") && ev.contains("v"), "2本＝拡大だけ（叩き・長押しにならない）: " + ev);
        near(2f, gv.zoom, "2本で拡げると 2 倍");
        ev.clear();
        g.down(6000, 3, 500, 250);
        g.down(6005, 4, 520, 250);
        g.up(6010, 4);
        g.move(6020, 3, 450, 250);   // 1本残って動かす＝移動
        g.allUp(6030, 3);
        ok(!ev.toString().contains("@"), "2本目を離した後の1本でもクリックしない: " + ev);
        ev.clear();
        g.down(7000, 5, 100, 100);
        g.cancel();
        g.tick(8000);
        eq("[]", ev.toString(), "取り消したら長押しも出ない");
        // なぞり始めにカーソルを指を着けた所へ（1回だけ）・軽: 端で止めていた触りは叩きにしない
        gv.reset();   // 拡大していない時のなぞり（拡大中は先に見る所を動かす＝zoomPanTest）
        final List<String> pts = new ArrayList<>();
        Screen.Gest g2 = new Screen.Gest(gv, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                pts.add("tap" + b);
            }

            public void scroll(int vv, int hh) {
                pts.add("s");
            }

            public void viewChanged() {
            }

            public void point(float x, float y) {
                pts.add("p@" + (int) x + "," + (int) y);
            }
        });
        g2.smooth = false;
        g2.slop = 10;
        g2.down(9000, 1, 50, 60);
        g2.move(9010, 1, 50, 90);
        g2.move(9020, 1, 50, 150);
        g2.allUp(9030, 1);
        eq("[p@50,60, s]", pts.toString(), "なぞり始めに1回だけ動かしてからスクロール");
        pts.clear();
        g2.down(9100, 2, 70, 80);
        g2.scrollNow();
        g2.tick(9900);
        g2.allUp(9950, 2);
        eq("[p@70,80]", pts.toString(), "流し始めた触りは叩き・長押しにならない");
        eq("tap 3 1 2 m", Screen.tap(3, 1, 2, 'm'), "動かすだけの行");
        flingTest(gv);
        zoomPanTest();
        zoomGain159();   // 拡大中のスクロールの量（拡大の倍率で割る・速い時だけ前の量へ）
        smoothTest();
        smoothZoomTest();
        keepTest();
        longHoldMoveTest();
        keepMarksTest();
        turnTest();
        drawKeyTest();
        roiTest();
        moveTest();
        // GL の面の四角（左下・右下・左上・右上）
        eq("[-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0]", Arrays.toString(Screen.ndcQuad(new float[]{0, 0, 200, 100}, 200, 100)), "面いっぱい");
        eq("[0.0, -0.5, 1.0, -0.5, 0.0, 0.5, 1.0, 0.5]", Arrays.toString(Screen.ndcQuad(new float[]{100, 25, 200, 75}, 200, 100)),
                "右半分・縦の真ん中（上が +）");
        eq("[-2.0, -3.0, 2.0, -3.0, -2.0, 1.0, 2.0, 1.0]", Arrays.toString(Screen.ndcQuad(new float[]{-100, 0, 300, 200}, 200, 100)),
                "拡大で面の外へはみ出す所もそのまま（切るのは鋏）");

        // 送る口: USB・Wi-Fi でサーバーが screen を言った時だけ
        final FakeTcp usb = new FakeTcp();
        FakeTcp wifi = new FakeTcp();
        Out o = new Out(usb, wifi, new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.USB);
        eq(Out.Res.DOWN, o.screenTap(1, 2, 3, 'l'), "screen を言わない受け口には送らない（古い受け口は切る）");
        FakeTcp scr = new FakeTcp() {
            public boolean screen() {
                return true;
            }
        };
        Out o2 = new Out(scr, wifi, new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o2.setRoute(Out.Route.USB);
        eq(Out.Res.OK, o2.screenTap(9, 640, 360, 'r'), "送る");
        eq("tap 9 640 360 r", scr.sent.get(scr.sent.size() - 1), "tap の行");
        eq(Out.Res.DOWN, o2.screenTap(9, -1, 3, 'l'), "負の位置は送らない");
        eq(Out.Res.OK, o2.screenTap(9, 5, 6, 'm'), "動かすだけ");
        eq("tap 9 5 6 m", scr.sent.get(scr.sent.size() - 1), "動かすだけの行");
        o2.setRoute(Out.Route.BT);
        eq(Out.Res.DOWN, o2.screenTap(9, 1, 1, 'l'), "Bluetooth の道は映さない・押さない");
        o2.setRoute(Out.Route.USB);
        o2.setEditing(true);
        eq(Out.Res.EDITING, o2.screenTap(9, 1, 1, 'l'), "並べ替えの間は送らない");
    }

    static void peer(int port) throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) i;
        Link.Creds creds = new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        };
        final Link.State[] last = {null};
        final List<String> told = new ArrayList<>();
        final List<String> chs = new ArrayList<>();
        final List<String> shots = new ArrayList<>();
        Link link = new Link(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return TEST_PIN;
            }
        }), creds, new Link.Listener() {
            public void state(Link.State s) {
                last[0] = s;
            }

            public void released() {
            }

            public void addrs(List<io.github.kobaaiapps.waai.core.Addrs.Cand> t) {
                synchronized (told) {
                    told.add(t.toString());
                }
            }

            public void choices(Choice c) {
                synchronized (chs) {
                    chs.add(c.id + " " + c.kind + " " + c.title + " " + c.question + " " + c.options);
                }
            }

            public void answer(long id, int n, String code) {
                synchronized (chs) {
                    chs.add("answer " + id + " " + n + " " + code);
                }
            }

            public void frame(Screen.Frame f) {
                synchronized (shots) {
                    shots.add((f.video ? (f.key ? "vk " : "v ") : "") + f.id + " " + f.w + "x" + f.h + " " + new String(f.jpeg, StandardCharsets.ISO_8859_1));
                }
            }

            public void tapped(long id, String code) {
                synchronized (shots) {
                    shots.add("tapped " + id + " " + code);
                }
            }
        });
        link.start();
        waitFor(link, Link.State.UP, "Python の TLS 受け口につながる（Java の SSLSocket・値で固定）");
        // サーバーの選択肢（署名付き）を受け、choose の訳を受ける（Python の本物のサーバーと Java の Link の突き合わせ）
        for (int i = 0; i < 100 && link.choicesOk() == false; i++) Thread.sleep(20);
        ok(link.choicesOk(), "受け口が caps に choices を言う");
        ok(link.send("choose 77 0"), "答えを送れる");
        ok(link.send("choose 76 1"), "古い番号も送れる（受け口が断る）");
        long until = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < until) {
            synchronized (chs) {
                if (chs.size() >= 3) break;
            }
            Thread.sleep(20);
        }
        synchronized (chs) {
            // answer の 2 行はサーバーの別のスレッドが送る＝順は揺れる（2 回落ちた）＝選択肢を先頭に、answer は順を問わず照らす
            java.util.List<String> got = new java.util.ArrayList<>();
            for (Object o : chs) got.add(String.valueOf(o));
            eq("77 wrap_up 試験 進めますか [はい, いいえ]", got.isEmpty() ? "" : got.get(0), "選択肢が先");
            java.util.List<String> ans = got.size() > 1 ? new java.util.ArrayList<>(got.subList(1, got.size())) : new java.util.ArrayList<String>();
            java.util.Collections.sort(ans);
            eq("[answer 76 1 gone, answer 77 0 ok]", ans.toString(), "選択肢と訳（answer の順は問わない）");
        }
        // 映す（Python の本物のサーバー・偽の撮り手）＝画像の行の印と形・tap の訳を突き合わせる
        ok(link.screenOk(), "受け口が caps に screen を言う");
        synchronized (shots) {
            eq("[]", shots.toString(), "view を言うまで絵は来ない");
        }
        ok(link.send(Screen.view(0, "app", 1)), "view を送れる");
        until = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < until) {
            synchronized (shots) {
                if (!shots.isEmpty()) break;
            }
            Thread.sleep(20);
        }
        synchronized (shots) {
            eq("[1 1280x720 JPEG-app-60]", shots.toString(), "署名の通った絵を受ける（1600×900 の窓を 1280 に縮めた大きさ）");
        }
        ok(link.send(Screen.view(1, "app", 1)), "受けたと言う");
        ok(link.send(Screen.tap(1, 640, 360, 'l')), "叩いた所を送れる");
        ok(link.send(Screen.tap(1, 100, 720, 'r')), "絵の外");
        ok(link.send(Screen.tap(99, 1, 1, 'l')), "知らない絵");
        until = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < until) {
            synchronized (shots) {
                if (shots.size() >= 4) break;
            }
            Thread.sleep(20);
        }
        synchronized (shots) {
            eq("[1 1280x720 JPEG-app-60, tapped 1 ok, tapped 1 out, tapped 99 old]", shots.toString(), "tap の訳");
        }
        ok(link.send(Screen.viewOff(1)), "止める");
        // 動画（サーバーが caps に h264・v を付けた view・行の後の二進が改行や 0 を含んでも崩れない・印と sha256 が合う）
        ok(link.h264Ok(), "受け口が caps に h264 を言う");
        ok(link.send(Screen.view(0, "app", 1, "v")), "v を付けた view を送れる");
        until = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < until) {
            synchronized (shots) {
                if (shots.size() >= 5) break;
            }
            Thread.sleep(20);
        }
        synchronized (shots) {
            eq("vk 2 1280x720 \u0000\u0000\u0000\u0001eVID\n\r\u0000ÿ-app", shots.size() >= 5 ? shots.get(4) : "なし",
                    "動画の1枚（鍵の絵）を二進のまま受ける");
        }
        ok(link.send("ping"), "その後の行も読める（流れが崩れていない）");
        Thread.sleep(300);
        eq(Link.State.UP, link.state(), "動画の後もつながったまま");
        ok(link.send(Screen.viewOff(2)), "止める");
        ok(link.send("text 44GC8J-YgA"), "文字を送れる");
        ok(link.send("move 3 4"), "動きを送れる");
        Thread.sleep(300);
        eq(Link.State.UP, link.state(), "受け口に断られない（印と TLS の内側が合っている）");
        // サーバーが開けている網の口の住所を、署名付きで知らせる（試験のサーバーは 127.0.0.2 を拠点の網の口として開ける＝私的でない住所なので捨てられ、Tailscale の住所の偽物は形で受ける）
        synchronized (told) {
            eq("[[ts=100.100.100.100]]", told.toString(), "署名の通った住所の知らせを受ける（工場の網の候補は私的な住所だけ）");
        }
        link.stop();
        // 値の違う証明書なら断る
        Link bad = new Link(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return "13bcea77e6cf5fc75d4b71cb6867d903a728737c93f3f5cc9321854a2da3f74c";
            }
        }), creds, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        bad.start();
        waitFor(bad, Link.State.BADPIN, "値の違う証明書には BADPIN（つながったと出さない）");
        ok(!bad.send("text QUJD"), "BADPIN の間は送らない");
        bad.stop();
        // 素の TCP の Link はサーバーに断られる（TLS でない）
        Link plain = new Link("127.0.0.1", port, creds, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        plain.retryMs = 200;
        plain.start();
        long end = System.currentTimeMillis() + 1500;
        while (System.currentTimeMillis() < end) {
            ok(plain.state() != Link.State.UP, "素の TCP ではつながらない");
            Thread.sleep(50);
        }
        plain.stop();
    }

    // ---- チャットの選択肢・BLE の自前の通り道

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static void choices() throws Exception {
        Choice c = Choice.parse("choices 12 wrap_up 1700000000000 " + b64("経費の点検") + " " + b64("進めますか") + " " + b64("はい") + " " + b64("いいえ"));
        eq(12L, c.id, "番号");
        eq("wrap_up", c.kind, "種類");
        eq("経費の点検", c.title, "会話の名前");
        eq("進めますか", c.question, "問い");
        eq("[はい, いいえ]", c.options.toString(), "選択肢");
        ok(!c.stale(1700000000000L + 29 * 60000), "29 分は出す");
        ok(c.stale(1700000000000L + 31 * 60000), "30 分を過ぎたら消す");
        // 見るだけの間の4択の音はカードごとに1回（済ませたカード・カードが無い時は鳴らさない）
        eq(true, Choice.newFor(5, -1), "1.43: 初めての札は鳴らす");
        eq(false, Choice.newFor(5, 5), "1.43: 同じ札は鳴らさない");
        eq(true, Choice.newFor(6, 5), "1.43: 次の札は鳴らす");
        eq(false, Choice.newFor(-1, 5), "1.43: 札が無い");
        eq("今", Choice.ago(1000, 50000), "1 分より前は「今」");
        eq("3 分前", Choice.ago(0, 3 * 60000 + 5), "分");
        Choice n = Choice.parse("choices 13 none");
        ok(n.none() && n.stale(0) && n.id == 13, "none は消す");
        Choice e = Choice.parse("choices 14 ask 1 . . " + b64("A"));
        eq("", e.title + e.question, "空の名前・問いは「.」");
        for (String bad : new String[]{"choices x none", "choices 1 ask 1 . .", "choices 1 ask 1 . . ***", "choices 1 Ask 1 . . QQ",
                "choices 1 ask 1 . . QQ QQ QQ QQ QQ", "choices 1 ask 1 . . .", "addrs 1 none", "choices 1 ask x . . QQ"}) {
            ok(Choice.parse(bad) == null, "形の違う行は捨てる: " + bad);
        }
        Object[] a = Choice.answer("answer 12 1 window");
        eq("[12, 1, window]", Arrays.toString(a), "答えの訳");
        ok(Choice.answer("answer 12 x ok") == null && Choice.answer("answer 12 1") == null, "形の違う答えは捨てる");
        ok(Choice.say("window", "はい").contains("Claude のウィンドウ"), "ウィンドウの訳");
        ok(Choice.say("gone", "はい").contains("もう次へ"), "進んだ訳");
        ok(Choice.say("old", "はい").contains("古い"), "古い訳");
        // カードの担当の訳（打たなかった・送らなかった訳を言葉で・知らない語は「選べませんでした（語）」）
        ok(Choice.say("nosession", "はい").contains("その会話"), "会話を開けない");
        // アプリの 2 画面でその会話を見分けられない＝「1 画面で開いて」（返事・会話のパネルの送りも Choice.say に落ちる）
        ok(Choice.say("split", "はい").contains("2 画面") && Choice.say("split", "はい").contains("1 画面"), "2画面の訳");
        ok(Reply.say("split").contains("2 画面"), "2画面の訳（返事の板）");
        ok(io.github.kobaaiapps.waai.core.Conv.frontNote("split").contains("2 画面"), "2画面の訳（PC で開く）");
        ok(Choice.say("draft", "はい").contains("書きかけ"), "書きかけ");
        ok(Choice.say("diff", "はい").contains("送らずに消しました"), "化けたら送らずに消す");
        ok(Choice.say("dirty", "はい").contains("字が残っています"), "消せなかった");
        ok(Choice.say("ime", "はい").contains("日本語入力"), "日本語入力を切れない");
        ok(Choice.say("stop", "はい").contains("設定"), "止めている");
        ok(Choice.say("nosent", "はい").contains("確かめて"), "送れたか分からない");
        ok(Choice.say("unsent", "はい").contains("「送信」を押せませんでした"), "11/13: 選んだが送信は押していない（押し直せる）");
        eq("[12, 0, nosession]", Arrays.toString(Choice.answer("answer 12 0 nosession")), "新しい語も読める（12 字まで）");
        ok(Choice.say("zzz", "はい").contains("zzz"), "知らない語はそのまま");
        ok(Choice.say("noq", "はい").contains("問いが見当たりません"), "古い札・答えた札");
        ok(Choice.say("busy", "はい").contains("前の選択肢"), "前の選択肢を入力している");
        for (String code : new String[]{"ok", "gone", "old", "window", "nosession", "nowin", "nobox", "draft", "ime", "diff", "dirty",
                "nosent", "unsent", "stop", "nopick", "error", "noq", "unsafe", "busy"}) {
            ok(Choice.answer("answer 1 0 " + code) != null, "受け口の語は電話の形に収まる: " + code);
        }

        // Pipe: つなぐと hello・書いた分は Sink へ・入れた分を読む・時間切れ・閉じると -1・溢れたら閉じる
        final List<String> out = new ArrayList<>();
        Pipe p = new Pipe(new Pipe.Sink() {
            public boolean send(byte[] b) {
                out.add(new String(b, StandardCharsets.UTF_8));
                return true;
            }
        });
        p.connect(null, 2000);
        eq("[hello\n]", out.toString(), "つなぐと hello");
        p.getOutputStream().write("x\n".getBytes(StandardCharsets.UTF_8));
        eq("x\n", out.get(1), "書いた分は通知へ");
        p.feed("ab".getBytes(StandardCharsets.UTF_8));
        p.feed("c".getBytes(StandardCharsets.UTF_8));
        byte[] buf = new byte[8];
        eq(2, p.getInputStream().read(buf, 0, 8), "書かれた分を読む");
        eq(1, p.getInputStream().read(buf, 0, 8), "続き");
        p.setSoTimeout(50);
        boolean timedOut = false;
        try {
            p.getInputStream().read(buf, 0, 8);
        } catch (java.net.SocketTimeoutException ex) {
            timedOut = true;
        }
        ok(timedOut, "来なければ時間切れ（Link はつなぎ直す）");
        p.feed(new byte[Pipe.MAX_IN + 1]);
        ok(p.isClosed(), "溢れたら閉じる");
        eq(-1, p.getInputStream().read(buf, 0, 8), "閉じたら -1");

        // Link を Pipe の上で（偽の PC＝hello で合言葉を出し、印付きの ok・caps・選択肢・答えを返す）
        sideLink();

        // Out: Bluetooth の道で自前の道がつながっていれば、文字・キー・Ctrl＋Enter はそちら（日本語も）・選択肢の答えもそちら
        FakeTcp usb = new FakeTcp(), side = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean mods() {
                return true;
            }

            public boolean paste() {
                return true;
            }
        };
        FakeBt bt = new FakeBt();
        Out o = new Out(usb, new FakeTcp(), bt, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.BT);
        eq(Out.Res.NOT_ASCII, o.text("あ"), "自前の道が無ければ今までどおり英数だけ");
        eq(Out.Res.DOWN, o.choose(1, 0), "答えを送る道が無い");
        ok(!o.canChoose(), "選択肢は出さない");
        o.setSide(side);
        ok(o.sideUp() && o.canChoose(), "自前の道が UP");
        bt.sent.clear();
        eq(Out.Res.OK, o.text("日本語", true), "自前の道なら日本語も");
        eq(Out.Res.OK, o.key("enter"), "キーも自前の道（字の後ろに並ぶ）");
        eq(Out.Res.OK, o.ctrlEnter(), "Ctrl＋Enter も");
        eq(Out.Res.OK, o.choose(7, 2), "答え");
        eq("[" + Proto.text("日本語") + ", key enter, key enter, mod ctrl 1, key enter, mod ctrl 0, choose 7 2]", side.sent.toString(), "自前の道の行");
        eq(0, bt.sent.size(), "HID では送らない");
        o.setCtrl(Out.CTRL_LOCK);
        side.sent.clear();
        eq(Out.Res.OK, o.text("c"), "Ctrl の間は HID（Ctrl＋C）");
        eq(0, side.sent.size(), "Ctrl の間は自前の道に送らない");
        o.setCtrl(Out.CTRL_OFF);
        o.setPaste(true);
        side.sent.clear();
        eq(Out.Res.OK, o.text("貼る日本語", true), "1.74.15: 自前の道も setPaste 時は paste 命令");
        eq("[" + Proto.paste("貼る日本語") + ", key enter]", side.sent.toString(), "自前の道の paste 行");
        o.setPaste(false);
        side.up = false;
        ok(!o.sideUp(), "自前の道が切れた");
        eq(Out.Res.NOT_ASCII, o.text("あ"), "切れたら英数だけに戻る");
        o.setRoute(Out.Route.USB);
        eq(Out.Res.DOWN, o.choose(7, 0), "受け口が choices を言わない（古い受け口）＝choose を送らない（送ると切られる）");
        ok(!usb.sent.contains("choose 7 0"), "古い受け口には送らない");
        o.setEditing(true);
        eq(Out.Res.EDITING, o.choose(7, 0), "並べ替えの間は送らない");

        // say の b（送れた後に前の会話へ戻す）は、⚙ が「戻す」でサーバーが sayback を言った時だけ付ける
        final boolean[] backCap = {false};
        FakeTcp ru = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean replies() {
                return true;
            }

            public boolean sayBack() {
                return backCap[0];
            }
        };
        Out ro = new Out(ru, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        ro.setRoute(Out.Route.USB);
        eq(Out.Res.OK, ro.say("say 5 - aGk", true), "古い受け口（sayback なし）へも送る");
        eq("say 5 - aGk", ru.sent.get(ru.sent.size() - 1), "古い受け口には b を付けない（4つ目を断って切られる）");
        backCap[0] = true;
        eq(Out.Res.OK, ro.say("say 5 - aGk", true), "戻す");
        eq("say 5 - aGk b", ru.sent.get(ru.sent.size() - 1), "sayback の受け口へは b を付ける");
        eq(Out.Res.OK, ro.say("say 5 - aGk", false), "今の会話のまま");
        eq("say 5 - aGk", ru.sent.get(ru.sent.size() - 1), "既定は b なし");
        eq(Out.Res.OK, ro.say("say 5 - aGk"), "1.32 の形");
        eq("say 5 - aGk", ru.sent.get(ru.sent.size() - 1), "1.32 の形は b なし");
        int had = ru.sent.size();
        eq(Out.Res.DOWN, ro.say("say 5 - aGk b", true), "形の違う行（b を2つにしない）");
        eq(had, ru.sent.size(), "送らない");
        // 空の「送る」（hint）はサーバーが hint を言った時だけ（古いサーバーは知らない命令で切る）
        ok(!ro.canHint(), "hint を言わない受け口");
        eq(Out.Res.DOWN, ro.hint(5, true), "古い受け口へは hint を送らない");
        eq(Out.Res.DOWN, ro.hint(-1, false), "書く板も");
        eq(had, ru.sent.size(), "送らない（hint）");
        final boolean[] hintBack = {false};
        FakeTcp hu = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean replies() {
                return true;
            }

            public boolean hint() {
                return true;
            }

            public boolean sayBack() {
                return hintBack[0];
            }
        };
        Out ho = new Out(hu, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        ho.setRoute(Out.Route.USB);
        ok(ho.canHint(), "hint を言う受け口");
        eq(Out.Res.OK, ho.hint(-1, true), "書く板（back は付けない）");
        eq(Out.Res.OK, ho.hint(5, true), "札（sayback を言わない受け口へは b なし）");
        hintBack[0] = true;
        eq(Out.Res.OK, ho.hint(5, true), "札・戻す");
        eq(Out.Res.OK, ho.hint(6, false), "札・今の会話のまま");
        eq("[hint -, hint 5, hint 5 b, hint 6]", hu.sent.toString(), "hint の行");
        ho.setEditing(true);
        ok(!ho.canHint(), "並べ替えの間は出さない");
        eq(Out.Res.EDITING, ho.hint(5, false), "並べ替えの間は送らない");
        // seen はサーバーが seen を言った時だけ（古いサーバーは知らない命令で切る）
        ok(!ro.canSeen(), "seen を言わない受け口");
        eq(Out.Res.DOWN, ro.seen(9, true), "古い受け口へは送らない");
        eq(had, ru.sent.size(), "送らない（seen）");
        FakeTcp su = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean replies() {
                return true;
            }

            public boolean seen() {
                return true;
            }
        };
        Out so = new Out(su, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        so.setRoute(Out.Route.USB);
        ok(so.canSeen(), "seen を言う受け口");
        eq(Out.Res.OK, so.seen(9, true), "見た");
        eq(Out.Res.OK, so.seen(9, false), "戻す");
        eq("[seen 9 1, seen 9 0]", su.sent.toString(), "seen の行");
        so.setEditing(true);
        eq(Out.Res.EDITING, so.seen(9, true), "並べ替えの間は送らない");
        // 書くパネルの送り＝改行を「送らない改行」で打てない道・修飾の段の間は送らない
        eq(Out.Res.NO_NEWLINE, ro.writeText("1行目\n2行目", false), "caps に nl の無い受け口へ改行は送らない（Enter になる）");
        int had2 = ru.sent.size();
        eq(Out.Res.OK, ro.writeText("1行だけ", false), "改行が無ければ送る");
        eq(had2 + 1, ru.sent.size(), "1行で送った");
        FakeTcp nu = new FakeTcp() {
            public boolean mods() {
                return true;
            }

            public boolean nlOk() {
                return true;
            }
        };
        Out no = new Out(nu, new FakeTcp(), new FakeBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        no.setRoute(Out.Route.USB);
        eq(Out.Res.OK, no.writeText("1行目\n2行目", false), "nl の受け口へは改行も送る");
        eq(Out.Res.OK, no.setCtrl(Out.CTRL_LOCK), "Ctrl 固定");
        int had3 = nu.sent.size();
        eq(Out.Res.MODS, no.writeText("abc", false), "Ctrl の段の間は送らない（Ctrl＋字になる）");
        eq(had3, nu.sent.size(), "何も送らない");
        no.setCtrl(Out.CTRL_OFF);
        FakeBt hb = new FakeBt();
        Out bo = new Out(new FakeTcp(), new FakeTcp(), hb, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        bo.setRoute(Out.Route.BT);
        eq(Out.Res.NO_NEWLINE, bo.writeText("a\nb", false), "Bluetooth のキーボードでは改行は本物の Enter＝送らない");
        eq(0, hb.sent.size(), "Bluetooth へも何も送らない");
        eq(0, io.github.kobaaiapps.waai.core.Reply.clampAfter(7), "知らない値は既定");
        eq(1, io.github.kobaaiapps.waai.core.Reply.clampAfter(1), "前の会話へ戻す");
        ok(io.github.kobaaiapps.waai.core.Link.capsForTest("caps reply sayback " + "0".repeat(64)).contains("sayback"), "caps の sayback");

        // サーバーが打つ前に Ctrl・Shift を離す＝スマホの段も合わせる
        FakeTcp u2 = new FakeTcp() {
            public boolean choices() {
                return true;
            }

            public boolean mods() {
                return true;
            }
        };
        FakeTcp side2 = new FakeTcp() {
            public boolean choices() {
                return true;
            }
        };
        FakeBt bt2 = new FakeBt();
        Out o2 = new Out(u2, new FakeTcp(), bt2, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        final int[] fired = {0};
        o2.setModListener(new Out.ModListener() {
            public void mods(int ctrl, int shift) {
                fired[0]++;
            }
        });
        o2.setSide(side2);
        o2.setRoute(Out.Route.USB);
        eq(Out.Res.OK, o2.setCtrl(Out.CTRL_LOCK), "USB: Ctrl 固定");
        o2.key("enter");
        eq(Out.Res.OK, o2.choose(9, 0), "USB: 答え");
        int f = fired[0];
        o2.choiceTyped();
        eq(Out.CTRL_OFF, o2.ctrl(), "答えが ok＝受け口が Ctrl を離した＝電話も切");
        ok(fired[0] > f, "釦を描き直す知らせ");
        u2.sent.clear();
        o2.key("esc");
        eq("[key esc]", u2.sent.toString(), "その後のキーに Ctrl が付かない（mod ctrl 0 も送らない）");
        o2.setRoute(Out.Route.BT);
        o2.setCtrl(Out.CTRL_LOCK);
        o2.text("c");   // HID で Ctrl を押す
        bt2.sent.clear();
        eq(Out.Res.OK, o2.choose(10, 1), "Bluetooth: 答えは自前の道");
        eq(Out.CTRL_OFF, o2.ctrl(), "Bluetooth: 送る前に段を切に");
        ok(bt2.sent.contains("1:0000000000000000"), "Bluetooth: 送る前に HID の Ctrl を離す: " + bt2.sent);
        eq("[choose 10 1]", side2.sent.toString(), "自前の道へ答え");

        // パネルが出て 600ms は押せない・暗い時に来たら明るくしても最初の触りは捨てる
        ok(!Choice.armed(1000, 1599), "出て 599ms は押せない");
        ok(Choice.armed(1000, 1600), "600ms から押せる");
        io.github.kobaaiapps.waai.core.Dim d = new io.github.kobaaiapps.waai.core.Dim();
        d.after = 1000;
        d.wake(0);
        ok(d.tick(1500, false), "暗くなる");
        d.show(1600);
        ok(!d.dark(), "選択肢が来た＝明るく戻す");
        ok(!d.tick(1700, false), "戻した後はすぐ暗くしない");
        ok(d.down(1800), "戻した後の最初の触りは捨てる（釦を押さない）");
        ok(d.up(1850, true), "その触りの離しも捨てる");
        ok(!d.down(1900), "次の触りは効く");
        d.up(1950, true);
        d.show(2000);
        ok(!d.down(2010), "暗くない時の show は何もしない");
        d.up(2020, true);
        ok(d.tick(3100, false), "また暗くなる");
        d.show(3200);
        d.wake(3300);
        ok(!d.down(3400), "画面に戻った（wake）なら捨てない");
    }


    static PcStore.Main main(String host, String label, String pin) {
        return new PcStore.Main(host, label, "x7pro", "ef".repeat(32), 18777, pin, "10.0.41.6", null, null);
    }

    static void v131() throws Exception {
        String pinS = "cd".repeat(32), pinO = "aa".repeat(32), pinL = "bb".repeat(32);
        PcStore.Pc bravo = new PcStore.Pc("pc-bravo", "加工", "x7pro", "ab".repeat(32), 18777, pinS, "10.0.41.6", "100.127.255.108", null);
        PcStore.Pc alpha = new PcStore.Pc("pc-alpha", "開発", "x7pro", "ab".repeat(32), 18777, pinO, "10.0.41.25", null, "wifi=10.0.41.25");
        PcStore.Pc home = new PcStore.Pc("pc-charlie", "自宅", "x7pro", "ab".repeat(32), 18777, pinL, "10.0.132.4", "100.127.255.21", null);
        List<PcStore.Pc> l = new ArrayList<>();
        l = PcStore.upsert(l, home);
        l = PcStore.upsert(l, bravo);
        l = PcStore.upsert(l, alpha);
        // 名前（X7 の今: 1台目は PC で pair した古い鍵＝名前なし・証明書は PC の物）
        PcStore.Main old = main(null, null, pinS);
        ok(old.has(), "古い1台目も鍵はある");
        PcStore.show(PcStore.EMPTY, l);
        eq("メイン PC（名前不明）", PcStore.name(null), "鍵の無い1台目");
        PcStore.show(main(null, null, "99".repeat(32)), l);
        eq("メイン PC（名前不明）", PcStore.name(null), "名前も同じ証明書も無い＝名前不明");
        eq("1", PcStore.mark(null), "丸は「1」");
        PcStore.show(old, l);
        eq("加工（pc-bravo）", PcStore.name(null), "名前の無い1台目は同じ証明書の 2台目から当てる");
        ok(PcStore.mainGuessed(), "当てた印");
        PcStore.show(main("pc-alpha", "開発", pinO), l);
        eq("開発（pc-alpha）", PcStore.name(null), "pair で入った名前");
        ok(!PcStore.mainGuessed(), "当てていない");
        PcStore.show(main("pc-bravo", null, pinS), l);
        eq("pc-b（pc-bravo）", PcStore.name(null), "名前が無ければ id の頭");
        eq("加工（pc-bravo）", PcStore.name(bravo), "2台目の名前");
        // 2台目を1台目に（X7 の直し）: 古い1台目は PC と同じ PC（証明書）＝捨てる・PC は並びから抜けて1台目へ
        PcStore.Swap s = PcStore.promote(old, l, "pc-bravo");
        eq("pc-bravo", s.main.host, "1台目になった");
        eq("加工", s.main.label, "名前も");
        eq("100.127.255.108", s.main.ts, "Tailscale の住所も持つ");
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(s.list).toString(), "並びから抜けた・古い1台目は戻らない（同じ PC の古い鍵）");
        ok(!PcStore.promoteKeeps(old, l, "pc-bravo"), "確かめの字: 古い1台目は捨てる");
        eq("[ts=100.127.255.108]", PcStore.told(s.main).toString(), "1台目の住所の候補に Tailscale");
        // 名前の分かる1台目（PC）を入れ替える＝前の1台目は 2台目へ移る
        PcStore.Main dev = main("pc-alpha", "開発", pinO);
        List<PcStore.Pc> l2 = PcStore.remove(l, "pc-alpha");
        PcStore.Swap s2 = PcStore.promote(dev, l2, "pc-bravo");
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(s2.list).toString(), "前の1台目は 2台目へ");
        eq("開発", PcStore.find(s2.list, "pc-alpha").label, "名前のまま");
        ok(PcStore.promoteKeeps(dev, l2, "pc-bravo"), "確かめの字: 2台目へ移る");
        eq(null, PcStore.promote(dev, l2, "nai"), "無い id");
        // pair: 新しい1台目と同じ PC の 2台目は消す・前の1台目（別の PC・名前あり）は 2台目へ
        List<PcStore.Pc> ap = PcStore.afterPair(dev, main("pc-bravo", "加工", pinS), l2);
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(ap).toString(), "加工端末の 2台目は消え・開発端末が 2台目へ");
        List<PcStore.Pc> ap2 = PcStore.afterPair(old, main("pc-bravo", "加工", pinS), l);
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(ap2).toString(), "名前の分からない前の1台目は捨てる・同じ証明書の 2台目も消す");
        List<PcStore.Pc> ap3 = PcStore.afterPair(old, main(null, null, pinS), l);
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(ap3).toString(), "古い受け口の pair（名前なし）でも同じ証明書の 2台目は消す");
        List<PcStore.Pc> ap4 = PcStore.afterPair(main("pc-alpha", "開発", pinO), main("pc-alpha", "開発", pinO), PcStore.remove(l, "pc-alpha"));
        eq("[main, pc-charlie, pc-bravo]", PcStore.ids(ap4).toString(), "同じ PC で pair し直しても 2台目へは移さない");
        // pair-import: 1台目と同じ PC なら1台目を直す（USB の道を残す）・違えば 2台目へ
        PcStore.Main m1 = new PcStore.Main("pc-bravo", "加工", "x7pro", "ef".repeat(32), 18777, pinS, "10.0.41.6", null, "wifi=10.0.41.6");
        PcStore.Pc fresh = new PcStore.Pc("pc-bravo", "加工", "x7pro", "12".repeat(32), 18777, pinS, null, "100.127.255.108", null);
        PcStore.Swap im = PcStore.importPc(m1, PcStore.remove(l, "pc-bravo"), fresh);
        eq("12".repeat(32), im.main.key, "1台目の鍵が替わる");
        eq("10.0.41.6", im.main.pc, "網の住所は前のまま（届いた物に無ければ）");
        eq("wifi=10.0.41.6", im.main.addrs, "知らせた住所も残す");
        eq("[main, pc-charlie, pc-alpha]", PcStore.ids(im.list).toString(), "2台目には足さない");
        PcStore.Swap im2 = PcStore.importPc(dev, PcStore.remove(l, "pc-bravo"), fresh);
        eq(dev, im2.main, "違う PC は1台目を変えない");
        ok(PcStore.find(im2.list, "pc-bravo") != null, "2台目へ足す");
        PcStore.Swap im3 = PcStore.importPc(PcStore.EMPTY, PcStore.remove(l, "pc-bravo"), fresh);
        ok(PcStore.find(im3.list, "pc-bravo") != null, "1台目が空なら 2台目へ");
        // 名乗り: 名前の分からない1台目は覚える・名前は前の物を残す・形の違う値は無視
        PcStore.Main ln = PcStore.learn(main(null, null, pinO), "pc-alpha", "開発");
        eq("pc-alpha", ln.host, "名乗った id");
        eq("開発", ln.label, "名乗った名前");
        eq("加工", PcStore.learn(main(null, "加工", pinS), "pc-bravo", "ちがう").label, "前の名前を残す");
        PcStore.Main keep = main("pc-bravo", "加工", pinS);
        ok(PcStore.learn(keep, "pc-bravo", "加工") == keep, "同じなら替えない（書かない）");
        ok(PcStore.learn(keep, "pc-alpha", "開発") == keep, "分かっている別の id では上書きしない（査読 重5）");
        // 重なったカード（以前の「開発」が2つ）: 最後につながった方の鍵を残す
        PcStore.Main dupOld = new PcStore.Main(null, null, "x7pro", "77".repeat(32), 18777, pinO, "10.0.41.25", null, null);
        java.util.Map<String, Long> seenNew = new java.util.HashMap<>(), seenOldW = new java.util.HashMap<>();
        seenNew.put(PcStore.MAIN, 2000L);
        seenNew.put("pc-alpha", 1000L);
        seenOldW.put(PcStore.MAIN, 1000L);
        seenOldW.put("pc-alpha", 2000L);
        PcStore.Swap dn = PcStore.promote(dupOld, l, "pc-bravo", seenNew);
        eq("77".repeat(32), PcStore.find(dn.list, "pc-alpha").key, "1台目の方が新しくつながった＝その鍵を 2台目の札へ");
        ok(PcStore.promoteKeeps(dupOld, l, "pc-bravo", seenNew), "確かめの字: 移る");
        PcStore.Swap dw = PcStore.promote(dupOld, l, "pc-bravo", seenOldW);
        eq("ab".repeat(32), PcStore.find(dw.list, "pc-alpha").key, "2台目の方が新しい＝札のまま");
        eq("ok moved pc-alpha", PcStore.pairSaid(dupOld, main("pc-bravo", "加工", pinS), PcStore.afterPair(dupOld, main("pc-bravo", "加工", pinS), l, seenNew)),
                "pair の答えも「移した」");
        ok(PcStore.samePc(main("a", null, pinS), main(null, null, pinS)) && !PcStore.samePc(main("a", null, pinS), main("b", null, pinO)), "同じ PC の見分け");
        ok(PcStore.learn(keep, "Bad;x", "加工") == keep, "形の違う id は無視");
        ok(PcStore.learn(keep, "main", "加工") == keep, "main は無視");
        eq(null, new PcStore.Main("main", "長すぎる名前", null, null, 0, null, null, null, null).host, "main の id は持たない");
        eq(null, new PcStore.Main("x", "長すぎる名前", null, null, 0, null, null, null, null).label, "形の違う名前は持たない");
        ok(!PcStore.EMPTY.has(), "空の1台目");
        eq(null, old.asPc(), "名前の分からない1台目は 2台目にできない");
        eq("pc-b", main("pc-bravo", null, pinS).asPc().label, "名前が無ければ id の頭で 2台目に");

        // pair の答え（前の1台目のその後）
        eq("ok", PcStore.pairSaid(PcStore.EMPTY, main("pc-bravo", "加工", pinS), l), "前の1台目が無い");
        eq("ok same", PcStore.pairSaid(main("pc-bravo", "加工", pinS), main("pc-bravo", "加工", pinS), l), "同じ PC の入れ直し");
        eq("ok same", PcStore.pairSaid(old, main("pc-bravo", "加工", pinS), ap2), "名前の分からない古い鍵でも証明書が同じなら同じ PC");
        eq("ok moved pc-alpha", PcStore.pairSaid(dev, main("pc-bravo", "加工", pinS), ap), "名前の分かる前の1台目は 2台目へ");
        eq("ok dropped", PcStore.pairSaid(main(null, null, "99".repeat(32)), main("pc-bravo", "加工", pinS), l), "名前の分からない別の PC は捨てた");

        // 直してほしいの命令
        eq(null, Proto.fb("  \n "), "空は送らない");
        eq(null, Proto.fb("　 　"), "全角の空白・NBSP だけも空（受け口の strip と同じ）");
        eq("a b c", Proto.fbClean("　a\u001bb‮c "), "制御・書式の字は空白に・前後の空白を除く");
        eq("👨‍👩", Proto.fbClean("👨‍👩"), "絵文字をつなぐ ZWJ は残す");
        eq("ok kept pc-alpha", PcStore.pairSaid(dupOld, main("pc-bravo", "加工", pinS), PcStore.afterPair(dupOld, main("pc-bravo", "加工", pinS), l, seenOldW)),
                "同じ PC の札（新しい方）が残った＝kept");
        eq(null, Proto.fb("あ".repeat(Proto.FB_MAX + 1)), "長すぎる");
        String fb = Proto.fb("丸が\n小さい");
        eq("丸が 小さい", new String(java.util.Base64.getUrlDecoder().decode(fb.substring(3)), StandardCharsets.UTF_8), "改行は空白に");
        eq("加工", Proto.unb64Text(b64("加工")), "base64url を字に");
        eq(null, Proto.unb64Text("!!"), "壊れた base64");

        // ナビの帯の側（横の X7＝右に帯・パネルの px 800×400・画面の端からパネルまで 12px＝帯の当たりは 32−12＝20px）
        io.github.kobaaiapps.waai.core.Edge e = new io.github.kobaaiapps.waai.core.Edge();
        e.size(800, 400);
        e.grab = 24;
        e.sysSide = io.github.kobaaiapps.waai.core.Edge.RIGHT;
        e.sysPx = 20;
        ok(e.sysAt(790, 200), "右の端は Android の物");
        ok(!e.sysAt(770, 200) && !e.sysAt(10, 200), "内と左は違う");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.sideAt(790, 200), "右の帯を叩いても板は出ない");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.sideAt(775, 200), "右の帯の内寄りも出さない（その側からは出さない）");
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.sideAt(10, 200), "左の帯は今まで通り");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.grabAt(790, 100), "右から引き出さない");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.grabAt(805, 100), "右の板の外（余白）も");
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.grabAt(-4, 100), "左の余白から引き出す");
        ok(!e.drawerSide(io.github.kobaaiapps.waai.core.Edge.RIGHT) && e.drawerSide(io.github.kobaaiapps.waai.core.Edge.LEFT), "板を出す側");
        e.sysSide = io.github.kobaaiapps.waai.core.Edge.BOTTOM;   // 縦（下に帯）
        ok(e.sysAt(400, 390) && !e.sysAt(400, 370), "下の端");
        eq(io.github.kobaaiapps.waai.core.Edge.NONE, e.grabAt(5, 395), "左下の隅から上へなぞる＝ナビの帯（板にしない）");
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.grabAt(5, 300), "左の端の下の方でも隅でなければ引き出す");
        eq(io.github.kobaaiapps.waai.core.Edge.LEFT, e.sideAt(10, 200), "縦なら左右とも板を出す");
        eq(io.github.kobaaiapps.waai.core.Edge.RIGHT, e.sideAt(790, 200), "右も");
        e.sysPx = 0;
        ok(!e.sysAt(400, 399), "当たりが余白の中だけ（0 以下）なら板の中は当たらない");
        e.sysSide = io.github.kobaaiapps.waai.core.Edge.NONE;
        e.sysPx = 20;
        ok(!e.sysAt(799, 200) && !e.sysAt(400, 399), "帯を隠していなければ当たり無し");

        // キーボードの上へ寄せる（横のスマホ: パネル 2246×1000・帯の下 120 から・画像 1600×900）
        Screen.View v = new Screen.View();
        v.size(2246, 1000);
        v.image(1600, 900);
        v.area(150, 120, 2096, 1000);
        float s0 = v.scale();
        float[] d0 = v.dst();
        near(1000f, d0[3], "絵の下は板の下");
        v.keyboard(560);
        ok(v.keyboardCut(), "切っている");
        near(s0, v.scale(), "大きさは変えない");
        float[] d1 = v.dst(), ar = v.areaRect();
        near(560f, ar[3], "範囲の下はキーボードの上");
        near(560f, d1[3], "絵の下の端がキーボードのすぐ上（Claude の入力欄が見える）");
        near(120f, ar[1], "範囲の上は帯の下のまま（帯は動かない）");
        int[] bot = v.toImage((d1[0] + d1[2]) / 2, 555);
        ok(bot != null && bot[1] > 880, "キーボードのすぐ上を叩く＝PC の絵の下の方: " + (bot == null ? null : bot[1]));
        eq(null, v.toImage((d1[0] + d1[2]) / 2, 700), "キーボードの所は押さない");
        v.keyboard(600);   // 候補の段が消えた等で高さが変わる
        near(s0, v.scale(), "高さが変わっても大きさは同じ");
        near(600f, v.dst()[3], "下の端をそろえ直す");
        v.keyboard(-1);
        ok(!v.keyboardCut(), "しまった");
        near(s0, v.scale(), "前の大きさ");
        near(d0[1], v.dst()[1], "前の所へ戻る");
        // キーボードの間に上を見に動かした＝しまっても見ている所の上の端を保つ（拡大のまま）
        v.keyboard(560);
        float topBefore = v.dst()[1];
        v.panBy(0, 200);   // 指を下へ＝画像の上の方を見る
        ok(v.dst()[1] > topBefore, "上を見に動いた");
        v.keyboard(-1);
        near(s0, v.scale(), "大きさは保つ");
        near(120f, v.dst()[1], "拡大していなかった＝しまうと元の収まり（範囲の上から）");
        // 拡大していた時も同じ（倍率を保つ）
        v.reset();
        v.pinch(1000, 500, 1000, 500, 2f);
        float sz = v.scale();
        v.keyboard(560);
        near(sz, v.scale(), "拡大中も大きさを変えない");
        v.keyboard(-1);
        near(sz, v.scale(), "しまうと前の拡大");
        // 範囲が狭い時（キーボードが帯の下まで来た）も壊れない
        v.keyboard(100);
        ok(v.areaRect()[3] > v.areaRect()[1], "範囲は 1px 以上");
        v.keyboard(-1);

        // 前の鍵の交互（KeyTurn・-a〜d）: 接続ごと・新しい鍵から・前の鍵が無くなれば新しい鍵だけ
        io.github.kobaaiapps.waai.core.KeyTurn ka = new io.github.kobaaiapps.waai.core.KeyTurn(), kb = new io.github.kobaaiapps.waai.core.KeyTurn();
        ok(!ka.begin(false) && !ka.begin(false), "前の鍵が無ければいつも新しい鍵");
        StringBuilder seq = new StringBuilder();
        for (int i = 0; i < 5; i++) seq.append(ka.begin(true) ? "旧" : "新");
        eq("新旧新旧新", seq.toString(), "前の鍵がある間は新しい鍵から交互（同じ断られ方が続いても回る）");
        ok(!kb.begin(true) && kb.begin(true), "2本目の接続は自分の番で（1本目と打ち消し合わない）");
        ok(kb.current(), "今の試しは前の鍵");
        ok(!ka.begin(false) && !ka.current(), "前の鍵を消した後は新しい鍵");
        ok(!ka.begin(true), "また前の鍵が付いたら新しい鍵から");
        audit1113();

        // 名乗りの行（Link）: 印の合う host の行だけ受ける・形の違う物は読み飛ばす
        hostLine131();
        hintText141();
        rmeta159();
        rother1217();
    }

    /** rother（自分の言葉も受けるカードの印）を Link が読み、rmeta と同じくすぐ後の同じ番号の reply に 1 回だけ付ける（形・番号の違う物は付けない・印の違う行は切る）。 */
    static void rother1217() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 23);
        final String nonce = "0123456789abcdef0123456789abcdef";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void reply(Reply r) {
                synchronized (got) {
                    got.add(r.id + "/" + r.other + "/" + r.conv);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String lid = "local_0123abcd-0000-4000-8000-0123456789ab";
        String r5 = "reply 5 ask 1700000000000 b " + b64("名前") + " . " + b64("どれ") + " . " + b64("甲") + " " + b64("乙");
        String r6 = "reply 6 ask 1700000000000 b " + b64("名前") + " . " + b64("どれ") + " . " + b64("甲") + " " + b64("乙");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps reply", "rother 5", "rmeta 5 " + lid + " . .", r5,   // rother → rmeta → reply（サーバーの順）
                r5,                                    // 印は 1 回だけ（次の同じカードには付かない）
                "rother 9", r6,                        // 番号が違う＝付けない
                "rother x", r6,                        // 形が違う＝捨てる（切らない）
                "rother 6", r6}) {                     // rmeta の無いカードでも付く
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        w.append("rother 6 ").append("0".repeat(64)).append('\n');   // 印が違う＝切る
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う rother は受けない");
        synchronized (got) {
            eq("[5/true/" + lid + ", 5/false/null, 6/false/null, 6/false/null, 6/true/null]", got.toString(),
                    "rother はすぐ後の同じ番号の札に 1 回だけ・形や番号の違う物は付けない");
        }
        link.stop();
    }

    /** カードの添え（rmeta）を Link が読み、すぐ後の同じ番号の reply にだけ付ける（形の違う物・番号の違う物は付けない・印の違う行は切る）。 */
    static void rmeta159() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 21);
        final String nonce = "0123456789abcdef0123456789abcdef";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void reply(Reply r) {
                synchronized (got) {
                    got.add(r.id + "/" + r.conv + "/" + r.notes);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String lid = "local_0123abcd-0000-4000-8000-0123456789ab";
        String r5 = "reply 5 ask 1700000000000 b " + b64("名前") + " . " + b64("どれ") + " . " + b64("甲") + " " + b64("乙");
        String r6 = "reply 6 ask 1700000000000 b " + b64("名前") + " . " + b64("どれ") + " . " + b64("甲") + " " + b64("乙");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps reply", "rmeta 5 " + lid + " " + b64("甲の説明") + " .", r5,
                r5,                                    // 添えは 1 回だけ（次の同じカードには付かない）
                "rmeta 9 - . .", r6,                   // 番号が違う＝付けない
                "rmeta 6 bad . .", r6,                 // 形が違う＝捨てる（切らない）
                "rmeta 6 - . .", r6}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        w.append("rmeta 6 - . . ").append("0".repeat(64)).append('\n');   // 印が違う＝切る
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う rmeta は受けない");
        synchronized (got) {
            eq("[5/" + lid + "/[甲の説明, ], 5/null/[], 6/null/[], 6/null/[], 6//[, ]]", got.toString(),
                    "添えはすぐ後の同じ番号の札に 1 回だけ・形や番号の違う添えは付けない");
        }
        link.stop();
    }

    /** 送った候補の頭（hinttext）を Link が読み、次の hinted・said に 1 回だけ渡す（形の違う物は捨てる・印の違う行は切る）。 */
    static void hintText141() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 11);
        final String nonce = "0123456789abcdef0123456789abcdef";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void hinted(String code, String head) {
                synchronized (got) {
                    got.add("hinted/" + code + "/" + head);
                }
            }

            public void said(long id, String code, String head) {
                synchronized (got) {
                    got.add("said/" + id + "/" + code + "/" + head);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String d20 = "一二三四五六七八九十一二三四五六七八九十";
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps hint reply", "hinttext " + b64("はい、数えて"), "hinted ok", "hinted ok",
                "hinttext " + b64(d20 + "x"), "said 5 ok", "hinttext " + b64(d20 + "…"), "said 6 ok",
                "hinttext " + b64("前の字"), "said 7 OK", "hinted nohint"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        w.append("hinttext ").append(b64("偽")).append(' ').append("0".repeat(64)).append('\n');   // 印が違う＝切る
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う hinttext は受けない");
        synchronized (got) {
            eq("[hinted/ok/はい、数えて, hinted/ok/null, said/5/ok/null, said/6/ok/" + d20 + "…, hinted/nohint/null]", got.toString(),
                    "頭の字は次の hinted・said に 1 回だけ・形の違う頭は捨てる・形の違う said の後には持ち越さない");
        }
        link.stop();
    }

    /** 鍵の交互と住所の順・別の PC の pair の住所・行の切れ端。 */
    static void audit1113() throws Exception {
        // 改行の前に流れが終わった切れ端は行にしない（印が合わず「鍵が違う」のカードと 3 秒待ちになっていた）
        eq(null, new LineIn(new java.io.ByteArrayInputStream("ok 1 ab".getBytes(StandardCharsets.US_ASCII))).readLine(),
                "改行の前に終わった流れは null（切れ端を行にしない）");
        LineIn tailCut = new LineIn(new java.io.ByteArrayInputStream("ok 1\nchoices 12 ask".getBytes(StandardCharsets.US_ASCII)));
        eq("ok 1", tailCut.readLine(), "切れ端の前の行は読める");
        eq(null, tailCut.readLine(), "最後の切れ端は null");
        eq(null, tailCut.readLine(), "その後も null");
        StringBuilder half = new StringBuilder();
        for (int i = 0; i < 20000; i++) half.append("abcdefgh");   // 160KB＝溜め場所（64KB）より長い
        eq(null, new LineIn(new java.io.ByteArrayInputStream(half.toString().getBytes(StandardCharsets.US_ASCII))).readLine(),
                "溜め場所より長い切れ端も null");

        // 別の PC の pair が住所を言わなかった時、前の PC の住所を新しい1台目に残さない
        String pinS = "cd".repeat(32), pinO = "aa".repeat(32);
        PcStore.Main was = main("pc-bravo", "加工", pinS);   // pair の時の住所 10.0.41.6
        eq("10.0.41.25", PcStore.pairAddr(was, main("pc-alpha", "開発", pinO), "10.0.41.25"), "PC が言った住所を入れる");
        eq(null, PcStore.pairAddr(was, main("pc-alpha", "開発", pinO), null), "別の PC の pair で住所なし＝前の PC の住所を残さない");
        eq("10.0.41.6", PcStore.pairAddr(was, main("pc-bravo", "加工", pinS), null), "同じ PC の入れ直しは前の住所のまま");
        eq("10.0.41.6", PcStore.pairAddr(was, main(null, null, pinS), null), "名前が無くても証明書の値が同じなら同じ PC");
        eq(null, PcStore.pairAddr(new PcStore.Main(null, null, null, null, 0, null, null, null, null), main("pc-alpha", "開発", pinO), null),
                "前の1台目が無ければ住所なし");

        // 次に試す候補（RemoteService.nextNet の判断）
        eq(0, Addrs.next(3, 2, false, true, false), "探して見つけた＝頭から");
        eq(0, Addrs.next(3, -1, false, false, false), "候補が替わった＝頭から");
        eq(1, Addrs.next(3, 1, true, false, false), "つながっていた候補でつなぎ直す");
        eq(2, Addrs.next(3, 1, false, false, false), "つながらなかった＝次へ");
        eq(0, Addrs.next(3, 2, false, false, false), "最後の次は頭");
        eq(1, Addrs.next(3, 1, false, false, true), "鍵で断られた＝同じ住所をもう片方の鍵で");
        eq(0, Addrs.next(3, 1, false, true, true), "見つけた頭が先");
        ok(io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, false), "前の鍵があり・鍵で断られ・まだやり直していない＝同じ住所でもう1回");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(false, true, false), "前の鍵が無ければやり直さない（鍵は1つ）");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(true, false, false), "鍵で断られていなければ次の住所へ");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, true), "やり直しは1回だけ（両方の鍵で断られたら次の住所へ）");
        ok(io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, false, false, 1, false), "nextNet の形: 鍵で断られた住所をやり直す");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, false, true, 1, false), "探して見つけた時は頭が先（やり直さない）");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, false, false, -1, false), "候補が替わった時はやり直さない");
        ok(!io.github.kobaaiapps.waai.core.KeyTurn.again(true, true, false, false, 1, true), "つながっていた候補はやり直しではない（同じ住所でつなぎ直す）");
        // 鍵の交互（試しごと）と住所の順（試しごと）が同じ拍で回っても、届く住所に両方の鍵が行く。
        // 直す前: 候補が 2・4 個だと住所ごとに片方の鍵しか試されず、届く住所で ng key が続いた
        for (int size = 1; size <= 4; size++) {
            for (int good = 0; good < size; good++) {
                for (int wantOld = 0; wantOld < 2; wantOld++) {
                    for (int phase = 0; phase < 2; phase++) {
                        io.github.kobaaiapps.waai.core.KeyTurn k = new io.github.kobaaiapps.waai.core.KeyTurn();
                        if (phase == 1) k.begin(true);
                        int cur = -1, tries = 0;
                        boolean badKey = false, stayed = false, hit = false;
                        while (!hit && tries < 4 * size + 4) {
                            tries++;
                            boolean useOld = k.begin(true);   // Link は試しの始めに鍵を決め、その後で行き先を聞く
                            boolean again = io.github.kobaaiapps.waai.core.KeyTurn.again(true, badKey, stayed, false, cur, false);   // nextNet と同じ呼び方
                            cur = Addrs.next(size, cur, false, false, again);
                            stayed = again;
                            hit = cur == good && useOld == (wantOld == 1);
                            badKey = cur == good && !hit;   // 届いたが、この鍵は断られた（ほかの住所は届かない）
                        }
                        ok(hit, "候補 " + size + " 個・届くのは " + good + " 番・通るのは" + (wantOld == 1 ? "前" : "新しい") + "の鍵・拍 " + phase
                                + " → " + (4 * size + 4) + " 回の内につながる");
                    }
                }
            }
        }
        // 前の鍵が無い時（やり直さない）は今までの順のまま
        int c0 = -1;
        StringBuilder order = new StringBuilder();
        for (int n = 0; n < 5; n++) {
            c0 = Addrs.next(2, c0, false, false, c0 >= 0 && io.github.kobaaiapps.waai.core.KeyTurn.again(false, true, false));
            order.append(c0);
        }
        eq("01010", order.toString(), "鍵が1つなら断られても次の住所へ（今まで通り）");

        // 済みにしたカードが、言う前にサーバーの並びから消えていても落ちない（Integer と int の比べで NullPointerException だった）
        io.github.kobaaiapps.waai.core.Done dn = new io.github.kobaaiapps.waai.core.Done();
        dn.mark(5, 7, true, true);
        List<long[]> said = dn.due(new java.util.HashMap<Long, Integer>(), 10000);
        ok(said.size() == 1 && said.get(0)[0] == 5 && said.get(0)[1] == 1, "並びにもう無い札の済みも、一度は言う（落ちない）");
        eq(0, dn.due(new java.util.HashMap<Long, Integer>(), 10000 + io.github.kobaaiapps.waai.core.Done.RETRY_MS).size(), "言った後は届いたと見て忘れる");
        ok(dn.hidden(5, 7), "隠すのは続ける");
    }

    static void hostLine131() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 7);
        final String nonce = "ffeeddccbbaa99887766554433221100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void host(String id, String label, byte[] k) {
                synchronized (got) {
                    got.add(id + "/" + label + (java.util.Arrays.equals(k, key) ? "" : "/鍵が違う"));
                }
            }

            public void hinted(String code) {
                synchronized (got) {
                    got.add("hinted/" + code);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf mod shift paste choices nl fb hint", "host pc-bravo " + b64("加工"),
                "host Bad;x " + b64("加工"), "host pc-alpha " + b64("長すぎる名前"), "hinttext " + b64("はい"), "hinted nohint", "hinted NG"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        w.append("host pc-charlie ").append(b64("自宅")).append(' ').append("0".repeat(64)).append('\n');   // 印が違う＝切る
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う名乗りは受けない");
        synchronized (got) {
            eq("[pc-bravo/加工, pc-alpha/null, hinted/nohint]", got.toString(),
                    "印の合う名乗りだけ・形の違う id は読み飛ばす・形の違う名前は null・1.40: hinted は形の合う物だけ");
        }
        ok(link.fbOk(), "caps の fb");
        ok(link.hintOk(), "1.40: caps の hint");
        link.stop();
    }

    static void sideLink() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) i;
        final String nonce = "00112233445566778899aabbccddeeff";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        Link.Creds creds = new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        };
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, creds, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void choices(Choice c) {
                synchronized (got) {
                    got.add("choices " + c.id + " " + c.options);
                }
            }

            public void answer(long id, int n, String code) {
                synchronized (got) {
                    got.add("answer " + id + " " + n + " " + code);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "つなぐと hello（PC が新しい会話を始める）");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        String first = fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS);
        ok(first != null && first.startsWith("x7pro 1 ") && first.contains(" ping "), "合言葉の後に印付きの ping: " + first);
        String okBody = "ok 1", caps = "caps wheelf mod shift paste choices screen h264 net still keep slowstill",
                ch = "choices 5 wrap_up 1700000000000 . " + b64("進める？") + " " + b64("はい") + " " + b64("いいえ");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{okBody, caps, ch}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        w.append("choices 6 none ").append("0".repeat(64)).append('\n');   // 印の違う選択肢＝偽のサーバー＝切る（BADKEY）
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う選択肢の行は受けない（偽の受け口）");
        synchronized (got) {
            eq("[choices 5 [はい, いいえ]]", got.toString(), "印の合う選択肢だけ受ける");
        }
        // 印の合う caps の語から印が立つ（still と slowstill を取り違えない）
        ok(link.stillOk() && link.keepOk() && link.slowStillOk(), "caps の still・keep・slowstill の印");
        link.stop();
    }

    /** なぞりを速く離したら惰性で流す・遅く離す／止めてから離すと流さない・着けた指で止まり叩きにならない。 */
    static void flingTest(Screen.View gv) {
        final int[] sum = {0, 0};
        final List<String> taps = new ArrayList<>();
        Screen.Gest g = new Screen.Gest(gv, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                taps.add("tap" + b);
            }

            public void scroll(int vv, int hh) {
                sum[0] += vv;
                sum[1]++;
            }

            public void viewChanged() {
            }
        });
        g.smooth = false;
        g.slop = 10;
        g.step = 60;
        // 速く下へ（1.5 px/ms）なぞって離す
        g.down(10000, 1, 100, 100);
        for (int i = 1; i <= 10; i++) g.move(10000 + i * 10, 1, 100, 100 + i * 15);
        int dragged = sum[0];
        g.allUp(10105, 1);
        ok(g.flinging(), "速く離した＝流す");
        int steps = 0;
        long t = 10105;
        while (g.flingStep(t += 16) && steps < 1000) steps++;
        ok(!g.flinging() && steps > 20 && steps < 250, "流れはやがて止まる（こま " + steps + "）");
        int flung = sum[0] - dragged;
        // 流れる距離 ≒ 速さ × τ（1.5 × 325 ≒ 490px ＝ 60px で 1 段なら約 8 段＝980）
        ok(flung > 700 && flung < 1100, "流れた量（1/120 段）" + flung);
        ok(sum[0] > 0, "向きはなぞりと同じ（下へなぞる＝上へスクロール＝+）");
        // 遅く離す（0.1 px/ms）＝流さない
        sum[0] = 0;
        g.down(20000, 1, 100, 100);
        for (int i = 1; i <= 10; i++) g.move(20000 + i * 20, 1, 100, 100 + i * 2 + (i == 1 ? 20 : 0));
        g.allUp(20210, 1);
        ok(!g.flinging(), "遅く離した＝流さない");
        // 止めてから離す（最後の動きから 80ms 以上）＝流さない
        g.down(30000, 1, 100, 100);
        for (int i = 1; i <= 5; i++) g.move(30000 + i * 10, 1, 100, 100 + i * 20);
        g.allUp(30200, 1);
        ok(!g.flinging(), "止めてから離した＝流さない");
        // 流れている間に着けた指＝止めるだけ（離しても叩きにならない）・その次の叩きは叩き
        g.down(40000, 1, 100, 100);
        for (int i = 1; i <= 10; i++) g.move(40000 + i * 10, 1, 100, 100 + i * 15);
        g.allUp(40105, 1);
        ok(g.flinging(), "また流す");
        g.flingStep(40121);
        g.down(40200, 2, 300, 300);
        ok(!g.flinging() && !g.flingStep(40216), "着けた指で止まる");
        g.allUp(40260, 2);
        eq("[]", taps.toString(), "流れを止めた指は叩きにならない");
        g.down(41000, 3, 300, 300);
        g.allUp(41050, 3);
        eq("[tapl]", taps.toString(), "その次の叩きは叩き");
        // 取り消し（画面を離れた）で止まる
        g.down(50000, 1, 100, 100);
        for (int i = 1; i <= 10; i++) g.move(50000 + i * 10, 1, 100, 100 + i * 15);
        g.allUp(50105, 1);
        g.cancel();
        ok(!g.flinging(), "取り消しで止まる");
    }

    /**
     * 以前の試験の1回:拡大していないパネルで、1本の縦のなぞり（ts・ys）を ならし smooth の有無で回し、指を離した後（惰性を流しきるまで）も含めて
     * 送った量を drag（離すまで）と after（離した後）に分けて残す。twoAt>0 なら、その時刻に2本目の指を着ける（拡大縮小へ）。合計を返す。
     */
    static long smoothRun(boolean smooth, long[] ts, float[] ys, long upT, long twoAt, final List<Integer> drag, final List<Integer> after) {
        return smoothRun(smooth, ts, ys, upT, twoAt, drag, after, null);
    }

    /** cum があれば、触り（move）ごとのその時までの送りの合計を残す（遅れを比べる）。 */
    static long smoothRun(boolean smooth, long[] ts, float[] ys, long upT, long twoAt, final List<Integer> drag, final List<Integer> after,
                          List<Long> cum) {
        Screen.View v = new Screen.View();
        v.size(1000, 500);
        v.image(1000, 500);
        final boolean[] up = {false};
        Screen.Gest g = new Screen.Gest(v, new Screen.Sink() {
            public void tap(float x, float y, char b) {
            }

            public void scroll(int vv, int hh) {
                (up[0] ? after : drag).add(vv);
            }

            public void viewChanged() {
            }
        });
        g.smooth = smooth;
        g.slop = 10;
        g.step = 60;
        g.down(ts[0], 1, 100, ys[0]);
        for (int i = 1; i < ts.length; i++) {
            if (twoAt > 0 && ts[i] >= twoAt && twoAt > ts[i - 1]) g.down(twoAt, 2, 300, 300);
            g.move(ts[i], 1, 100, ys[i]);
            if (cum != null) {
                long c = 0;
                for (int x : drag) c += x;
                cum.add(c);
            }
        }
        up[0] = true;
        g.allUp(upT, 1);
        long t = upT;
        int n = 0;
        while (g.flingStep(t += 16) && n++ < 1000) {
        }
        long sum = 0;
        for (int x : drag) sum += x;
        for (int x : after) sum += x;
        return sum;
    }

    static int maxAbs(List<Integer> l) {
        int m = 0;
        for (int x : l) m = Math.max(m, Math.abs(x));
        return m;
    }

    /**
     * 送りを「指の速さ × 前の回からの ms × 1.5」（立ち上がりは半分から）までにし、越えた分を次の回へ回す。合計は変わらない。
     */
    static void smoothTest() {
        // X7 の速い払いの形（以前の測り: slop を越えた次の回が 2 こま分＝22px・その後 8ms ごとに 8px）・離して惰性
        long[] ts = {0, 47, 63, 71, 79, 87, 95, 103, 111, 119};
        float[] ys = {100, 130, 152, 160, 168, 176, 184, 192, 200, 208};
        List<Integer> rd = new ArrayList<>(), ra = new ArrayList<>(), sd = new ArrayList<>(), sa = new ArrayList<>();
        long rawSum = smoothRun(false, ts, ys, 125, 0, rd, ra);
        long smSum = smoothRun(true, ts, ys, 125, 0, sd, sa);
        eq(44, (int) Math.abs(rd.get(0)), "ならし無しの最初の送り＝22px＝44/120（続きは 16/120）");
        ok(Math.abs(sd.get(0)) <= 30, "最初の送りを抑える: " + sd);
        ok(maxAbs(sd) <= 30, "なぞっている間の送りは 30/120 まで: " + sd);
        ok(Math.abs(smSum - rawSum) <= 1, "惰性まで含めた合計は変わらない（" + rawSum + " と " + smSum + "）");
        // 途中の跳ね: 8ms ごとに 8px の中に 10ms で 20px（2 こま分まとめて届いた）・止めてから離す（惰性なし＝離した時に残りを送る）
        long[] t2 = {0, 30, 40, 48, 56, 64, 72, 82, 90, 98};
        float[] y2 = {100, 115, 123, 131, 139, 147, 155, 175, 183, 191};
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        rawSum = smoothRun(false, t2, y2, 300, 0, rd, ra);
        smSum = smoothRun(true, t2, y2, 300, 0, sd, sa);
        eq(40, maxAbs(rd), "ならし無しは途中に 40/120（続きは 16/120）");
        ok(maxAbs(sd) <= 32, "途中の跳ねを抑える: " + sd);
        ok(ra.isEmpty() && Math.abs(smSum - rawSum) <= 1, "離した時に残りを送る＝合計は同じ（" + rawSum + " と " + smSum + "・離した後 " + sa + "）");
        // 向きが逆になる: 残りは次の回へ持ち越さない（逆向きの動きと合わせてすぐ）＝合計は同じ・最後の送りは逆向き
        long[] t3 = {0, 30, 40, 48, 56, 64, 72, 80, 88};
        float[] y3 = {100, 115, 135, 143, 151, 143, 135, 127, 119};
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        rawSum = smoothRun(false, t3, y3, 300, 0, rd, ra);
        smSum = smoothRun(true, t3, y3, 300, 0, sd, sa);
        ok(Math.abs(smSum - rawSum) <= 1, "向きが逆でも合計は同じ（" + rawSum + " と " + smSum + "）");
        ok(sd.get(sd.size() - 1) < 0 && sa.isEmpty(), "逆向き（指を上へ＝−）に動いている間に残りを使い切る: " + sd + " / " + sa);
        // 2本目の指が着いた（拡大縮小へ）: なぞりの残りをその時に送る
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        rawSum = smoothRun(false, ts, ys, 125, 70, rd, ra);
        smSum = smoothRun(true, ts, ys, 125, 70, sd, sa);
        ok(Math.abs(smSum - rawSum) <= 1 && sa.isEmpty(), "2本目が着いたら残りを送る（" + rawSum + " と " + smSum + "・後 " + sa + "）");
        // ゆっくり（8ms ごとに 1.6px）は抑えない＝ならし無しと同じ並び
        long[] t4 = new long[30];
        float[] y4 = new float[30];
        for (int i = 0; i < 30; i++) {
            t4[i] = i * 8L;
            y4[i] = 100 + i * 1.6f;
        }
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        smoothRun(false, t4, y4, 500, 0, rd, ra);
        smoothRun(true, t4, y4, 500, 0, sd, sa);
        eq(rd.toString(), sd.toString(), "ゆっくりは今まで通り");
        // 遅れの上限（触りごとの送りの合計が、ならし無しより 1 段の 1/4（30/120）以上遅れない）と、離した後に一度に送る量
        lagCheck("X7 の速い払い", ts, ys, 125);
        lagCheck("途中の跳ね", t2, y2, 300);
        // 着けて 300ms 置いてから 3px/ms で払う（slop の中の動きなし）・止めてから離す
        long[] t5 = {0, 300, 308, 316, 324, 332, 340, 348, 356, 364, 600};
        float[] y5 = {100, 130, 154, 178, 202, 226, 250, 274, 298, 322, 322};
        lagCheck("置いてから払う", t5, y5, 700);
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        smoothRun(false, t5, y5, 700, 0, rd, ra);
        smoothRun(true, t5, y5, 700, 0, sd, sa);
        ok(Math.abs(sd.get(0)) * 2 >= Math.abs(rd.get(0)), "置いてから払っても最初の送りを潰さない（半分以上）: " + sd + " / " + rd);
        // 8ms に 1px で動かしてから 8ms に 30px へ速める（遅い→速い）
        long[] t6 = new long[22];
        float[] y6 = new float[22];
        t6[0] = 0;
        y6[0] = 100;
        for (int i = 1; i < 22; i++) {
            t6[i] = i * 8L;
            y6[i] = y6[i - 1] + (i < 16 ? (i == 1 ? 12 : 1) : 30);
        }
        lagCheck("遅い→速い", t6, y6, 400);
        // 8ms に 8px が並ぶ中の1回だけの3倍（24px）は、ならし無しの 0.6 倍以下に削る（1回だけの跳ねは追わない）・
        // 2回続けて速くなった（本当に速めた）時は追う
        long[] t7 = new long[16];
        float[] y7 = new float[16];
        t7[0] = 0;
        y7[0] = 100;
        for (int i = 1; i < 16; i++) {
            t7[i] = i * 8L;
            y7[i] = y7[i - 1] + (i == 1 ? 12 : i == 9 ? 24 : 8);
        }
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        smoothRun(false, t7, y7, 400, 0, rd, ra);
        smoothRun(true, t7, y7, 400, 0, sd, sa);
        ok(rd.contains(48) && maxAbs(sd) * 10 <= maxAbs(rd) * 6,
                "1回だけの3倍の跳ねは、なぞり中のどの送りもならし無しの最大の 0.6 倍以下（次の回へずらすだけにしない・最終確認 重1）: " + sd + " / " + rd);
        lagCheck("1回だけの跳ね", t7, y7, 400);
        // 再確認: 速い払い（8ms に 30px）の3回目に2こま分（60px）＝残りが溜まっていても跳ねを削る（ならし無しの最大の 0.85 倍以下）
        long[] t8 = {0, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80, 88};
        float[] y8 = {100, 106, 136, 166, 196, 256, 286, 316, 346, 376, 406, 436};
        rd.clear();
        ra.clear();
        sd.clear();
        sa.clear();
        smoothRun(false, t8, y8, 300, 0, rd, ra);
        smoothRun(true, t8, y8, 300, 0, sd, sa);
        ok(maxAbs(sd) * 100 <= maxAbs(rd) * 85, "速い払いの中の2こま分の跳ねも削る（0.85 倍以下）: " + sd + " / " + rd);
        lagCheck("速い払いの中の跳ね", t8, y8, 300);
    }

    /**
     * 触りごとの送りの合計が、ならし無しより遅れすぎない（跳ねの無いなぞりは 30/120・跳ねを受けた直後は残りの上限の2倍＝
     * 24px＝48/120 まで）・指を離した後の1回の送りは跳ねない・送りの最大はならし無しの最大の 1.25 倍まで・合計は同じ。
     */
    static void lagCheck(String what, long[] ts, float[] ys, long upT) {
        List<Integer> rd = new ArrayList<>(), ra = new ArrayList<>(), sd = new ArrayList<>(), sa = new ArrayList<>();
        List<Long> rc = new ArrayList<>(), sc = new ArrayList<>();
        long rawSum = smoothRun(false, ts, ys, upT, 0, rd, ra, rc);
        long smSum = smoothRun(true, ts, ys, upT, 0, sd, sa, sc);
        long lag = 0;
        for (int i = 0; i < rc.size(); i++) lag = Math.max(lag, Math.abs(rc.get(i)) - Math.abs(sc.get(i)));
        boolean spiky = false;   // ならし無しの送りに、前の送りの 1.6 倍を越えた回がある（跳ねを受けた＝残りを2倍まで許す）
        for (int i = 1; i < rd.size(); i++) if (Math.abs(rd.get(i)) * 10 > Math.abs(rd.get(i - 1)) * 16) spiky = true;
        int lagMax = spiky ? 48 : 30;
        ok(lag <= lagMax, what + ": 遅れは " + lagMax + "/120 まで（" + lag + "）・" + rc + " / " + sc);
        ok(Math.abs(smSum - rawSum) <= 1, what + ": 合計は同じ（" + rawSum + " と " + smSum + "）");
        int rawAfter = maxAbs(ra);
        ok(maxAbs(sa) <= Math.max(30, rawAfter + 8), what + ": 離した後の1回の送りは跳ねない（" + sa + " / ならし無し " + ra + "）");
        // 残りを返す回は 今の回の動き＋max(0.15 倍, 残りの 0.25 倍)＝残りが上限の2倍まで溜まっていても 1.2 倍ほど
        ok(maxAbs(sd) <= maxAbs(rd) * 1.25 + 2, what + ": なぞり中の送りの最大は、ならし無しの最大の 1.25 倍まで（残りを返す回も跳ねない・"
                + sd + " / " + rd + "）");
    }

    /**
     * 拡大中に端から PC へつないだスクロールの量。
     * 倍率の式（段・速さ・上下の限り）と、同じ指の動きで送る 1/120 段の合計（拡大なし・3 倍の遅い／速いなぞり・⚙ の 3 段）。
     */
    static void zoomGain159() {
        near(1f, Screen.Gest.zoomGain(1f, 0.1f, 1), "拡大していなければ 1");
        near(1f / 3, Screen.Gest.zoomGain(3f, 0.1f, 1), "ふつう・ゆっくり＝1/倍率（指に付いて動く）");
        near(1f, Screen.Gest.zoomGain(3f, 5f, 1), "ふつう・速い＝前の量");
        near(1f / 3, Screen.Gest.zoomGain(3f, 0.1f, 0), "遅い・ゆっくり＝1/倍率");
        near((float) (1 / Math.sqrt(3)), Screen.Gest.zoomGain(3f, 5f, 0), "遅い・速い＝1/√倍率");
        near((float) (1 / Math.sqrt(3)), Screen.Gest.zoomGain(3f, 0.1f, 2), "速い・ゆっくり＝1/√倍率");
        near(1f, Screen.Gest.zoomGain(3f, 5f, 2), "速い・速い＝前の量");
        near(1f / 3, Screen.Gest.zoomGain(3f, Float.NaN, 1), "速さが読めなければ一番ゆっくり");
        for (int lv = 0; lv < 3; lv++) {
            float prev = 0;
            for (float vv = 0; vv <= 3; vv += 0.05f) {
                float g = Screen.Gest.zoomGain(4f, vv, lv);
                ok(g >= prev - 1e-6f && g <= 1f + 1e-6f, "段 " + lv + ": 速いほど多く・前の量を越えない（" + vv + " → " + g + "）");
                prev = g;
            }
        }
        // 同じ指の動き（端に着いた所から下へ 400px）で送る量。density 2.625（スマホ）・step 94px（36dp）・slop 26px（10dp）
        float d = 2.625f;
        String[] what = {"拡大なし", "3 倍・ふつう", "3 倍・遅い", "3 倍・速い"};
        int[] slow = new int[4], fast = new int[4];
        for (int k = 0; k < 4; k++) {
            for (int sp = 0; sp < 2; sp++) {
                Screen.View v = new Screen.View();
                v.size(2000, 1000);
                v.image(2000, 1000);
                if (k > 0) v.pinch(1000, 500, 1000, 500, 3f);
                final int[] sum = {0};
                Screen.Gest g = new Screen.Gest(v, new Screen.Sink() {
                    public void tap(float x, float y, char b) {
                    }

                    public void scroll(int vv, int hh) {
                        sum[0] += vv;
                    }

                    public void viewChanged() {
                    }
                });
                g.slop = 10 * d;
                g.step = 36 * d;
                g.dpPx = d;
                g.zoomLevel = k == 2 ? 0 : k == 3 ? 2 : 1;
                // 先に上の端まで見る所を動かしておく（拡大中だけ・離して止める）
                if (k > 0) {
                    g.down(0, 1, 1000, 100);
                    for (int i = 1; i <= 60; i++) g.move(i * 16, 1, 1000, 100 + i * 20);
                    g.allUp(3000, 1);
                    near(1000f / 6, v.cy, what[k] + ": 上の端に着いた");
                    sum[0] = 0;
                }
                // ゆっくり＝16ms に 2px（0.05 dp/ms）・速く＝16ms に 80px（約 1.9 dp/ms）。端に着いた所から 400px＋slop
                float per = sp == 0 ? 2 : 80;
                long t = 10000;
                float y = 100;
                g.down(t, 1, 1000, y);
                float goal = 400 + 10 * d + 1;
                while (y - 100 < goal) {
                    t += 16;
                    y += per;
                    g.move(t, 1, 1000, y);
                }
                g.allUp(t + 300, 1);   // 止めてから離す＝流さない
                (sp == 0 ? slow : fast)[k] = sum[0];
            }
        }
        System.out.println("  1.59 拡大中のスクロール（端から 400px・1/120 段）: ゆっくり " + java.util.Arrays.toString(slow)
                + "・速く " + java.util.Arrays.toString(fast) + "（" + String.join("・", what) + "）");
        ok(Math.abs(slow[0] - fast[0]) <= 130, "拡大なしは速さで量が変わらない（今まで通り・" + slow[0] + " / " + fast[0] + "）");
        ok(slow[1] <= slow[0] / 2.5f, "3 倍・ふつう・ゆっくり＝前（拡大なしと同じ量）の 1/3 ほど（" + slow[1] + " / " + slow[0] + "）");
        ok(fast[1] >= fast[0] * 0.6f, "3 倍・ふつう・速く＝前の量に近い（" + fast[1] + " / " + fast[0] + "）");
        ok(fast[1] > slow[1] * 1.8f, "3 倍・ふつう: 速く払った時だけ多い（" + fast[1] + " / " + slow[1] + "）");
        ok(slow[2] <= slow[1] + 2 && fast[2] < fast[1], "遅い ≤ ふつう（" + slow[2] + "・" + fast[2] + "）");
        ok(slow[3] > slow[1] && fast[3] >= fast[1] - 2, "速い ≥ ふつう（" + slow[3] + "・" + fast[3] + "）");
        ok(fast[3] <= fast[0] + 130, "速いでも前の量を越えない（" + fast[3] + " / " + fast[0] + "）");
    }

    /** 拡大中（ならし入り）に端でつないでスクロールし、向きを変えて見る所を動かしてから離す＝離した後に前の向きへ流れない・合計は同じ。 */
    static void smoothZoomTest() {
        long[] sums = new long[2];
        List<Integer> after = new ArrayList<>();
        for (int run = 0; run < 2; run++) {
            Screen.View v = new Screen.View();
            v.size(1000, 500);
            v.image(1000, 500);
            v.pinch(500, 250, 500, 250, 2f);   // cy は 125〜375 で動ける
            final List<Integer> sends = new ArrayList<>();
            final boolean[] up = {false};
            final List<Integer> aft = new ArrayList<>();
            Screen.Gest g = new Screen.Gest(v, new Screen.Sink() {
                public void tap(float x, float y, char b) {
                }

                public void scroll(int vv, int hh) {
                    (up[0] ? aft : sends).add(vv);
                }

                public void viewChanged() {
                }
            });
            g.smooth = run == 1;
            g.slop = 10;
            g.step = 60;
            // 下へ速く: 上の端（cy 125）に着いて余りを PC のスクロールへ（つなぐ）・30px/8ms の跳ねも入れる
            g.down(0, 1, 500, 100);
            float y = 100;
            long t = 0;
            float[] steps = {20, 30, 60, 60, 60, 60, 120, 60, 60};
            for (float s : steps) {
                t += 8;
                y += s;
                g.move(t, 1, 500, y);
            }
            // 向きを変えて上へ（見る所が端から離れて動く＝PC へは送らない）
            for (int i = 0; i < 6; i++) {
                t += 8;
                y -= 20;
                g.move(t, 1, 500, y);
            }
            up[0] = true;
            g.allUp(t + 200, 1);   // 止めてから離す
            long s = 0;
            for (int x : sends) s += x;
            for (int x : aft) s += x;
            sums[run] = s;
            if (run == 1) after.addAll(aft);
        }
        ok(Math.abs(sums[0] - sums[1]) <= 1, "拡大中: 合計は同じ（" + sums[0] + " と " + sums[1] + "）");
        ok(after.stream().allMatch(x -> x <= 0), "拡大中: 向きを変えた後に、離した時に前の向き（＋）へ送らない: " + after);
    }

    /**
     * 拡大中の1本のなぞりは先に見る所を動かし（PC へは何も送らない）、
     * 端に着いて主な向きへ slop より押した分だけスクロール（その前に1回だけカーソルを指の所へ）。端でのもう一方の向きのぶれは送らない。
     * 惰性はつなぐ前なら端で止まる・つないだ後は流す。縦で拡大しても縦に余白がある向きはすぐスクロール。
     */
    static void zoomPanTest() {
        final List<String> ev = new ArrayList<>();
        Screen.View v = new Screen.View();
        v.size(1000, 500);
        v.image(1000, 500);   // 収めた倍率 1
        Screen.Gest g = new Screen.Gest(v, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                ev.add("tap" + b);
            }

            public void scroll(int vv, int hh) {
                ev.add("s" + vv + "," + hh);
            }

            public void viewChanged() {
                if (ev.isEmpty() || !ev.get(ev.size() - 1).equals("v")) ev.add("v");
            }

            public void point(float x, float y) {
                ev.add("p@" + (int) x + "," + (int) y);
            }
        });
        g.smooth = false;
        g.slop = 10;
        g.step = 60;
        // 拡大していない＝今まで通り（なぞり始めにカーソル・すぐスクロール）
        g.down(0, 1, 500, 250);
        g.move(10, 1, 500, 270);
        g.move(20, 1, 500, 330);
        g.allUp(200, 1);
        eq("[p@500,250, s120,0]", ev.toString(), "拡大していない時は今まで通り");
        near(250f, v.cy, "見る所は動かない");
        ev.clear();
        // 真ん中で 2 倍（見える範囲は画像の 500×250・真ん中は 250〜750 × 125〜375 で動ける）
        v.pinch(500, 250, 500, 250, 2f);
        near(2f, v.zoom, "2 倍");
        // 下へなぞる＝見る所が上へ（画像が指に付いて下へ・cy が board の px ÷ 2 減る）・PC へは何も送らない（カーソルも動かさない）
        g.down(1000, 1, 500, 250);
        g.move(1010, 1, 500, 270);   // slop（10）を越えた: 着けた所からの 20px のうち越えた 10px だけ動く
        near(245f, v.cy, "1.26.2: slop を越えた瞬間は越えた分（10px＝cy 5）だけ＝着けた所からの 20px を一度に動かさない（user「動き始めに一気に動く」）");
        g.move(1020, 1, 500, 370);
        g.allUp(1200, 1);            // 止めてから離した＝流さない
        eq("[v]", ev.toString(), "拡大中のなぞりは見る所を動かすだけ");
        near(195f, v.cy, "slop を越えた所から下へ 110px＝cy が 55 減る");
        near(500f, v.cx, "横はそのまま");
        ev.clear();
        // さらに下へ: 上の端（cy 125）まで動かし、端で余った 70px のうち slop（10）を超えた 60px をスクロール（60px で 1 段＝120）・その前にカーソルを1回
        g.down(2000, 1, 500, 100);
        g.move(2010, 1, 500, 120);   // slop を越えた 10px＝cy 195→190
        g.move(2020, 1, 500, 320);   // 200px: 端まで 130px・余り 70px
        g.move(2030, 1, 500, 350);   // つないだ後＝端の余りは全部スクロール（30px＝60）
        g.allUp(2200, 1);
        eq("[v, p@500,320, s120,0, s60,0]", ev.toString(), "端まで動かしてから、余りが slop を超えた分をスクロール");
        near(125f, v.cy, "上の端で止まる");
        ev.clear();
        // 横: 右へ（越えた 10px＋600px）＝左の端（cx 250）まで 490px 動かし、余り 110px のうち slop を超えた 100px を横のスクロール（指を右へ＝左へ＝-200）
        g.down(3000, 1, 100, 250);
        g.move(3010, 1, 120, 250);
        g.move(3020, 1, 720, 250);
        g.allUp(3200, 1);
        eq("[v, p@720,250, s0,-200]", ev.toString(), "横も端まで動かしてから余りをスクロール");
        near(250f, v.cx, "左の端で止まる");
        ev.clear();
        // 向きを逆に（⚙）してもスクロールの分だけ逆・見る所の動きは指に付いたまま
        g.reverse = true;
        g.down(4000, 1, 500, 400);
        g.move(4010, 1, 500, 380);
        g.move(4020, 1, 500, 280);   // slop を越えた所から上へ 110px＝見る所が下へ（cy +55）
        g.allUp(4200, 1);
        eq("[v]", ev.toString(), "逆でも見る所は指に付いて動く");
        near(180f, v.cy, "slop を越えた所から上へ 110px＝cy が 55 増える");
        g.reverse = false;
        ev.clear();
        // 拡大中の叩き・長押しは今まで通り
        g.down(5000, 1, 300, 300);
        g.allUp(5100, 1);
        g.down(6000, 1, 300, 300);
        g.tick(6600);
        g.allUp(6700, 1);
        eq("[tapl, tapr]", ev.toString(), "拡大中も叩く＝左・長押し＝右");
        ev.clear();
        // 惰性: 速く上へ払う＝見る所が下へ流れ、下の端（cy 375）に着いたら止まる（PC へはつながない）
        g.down(7000, 1, 500, 450);
        for (int i = 1; i <= 10; i++) g.move(7000 + i * 10, 1, 500, 450 - i * 15);
        g.allUp(7105, 1);
        ok(g.flinging(), "速く離した＝流す");
        long t = 7105;
        int steps = 0;
        while (g.flingStep(t += 16) && steps < 1000) steps++;
        near(375f, v.cy, "惰性で下の端まで流れる");
        ok(steps < 30, "端に着いたら流れは止まる（こま " + steps + "）");
        ok(ev.stream().noneMatch(e -> e.startsWith("s") || e.startsWith("p@")), "見る所を流しただけ＝PC へは何も送らない: " + ev);
        ev.clear();
        // 端に着いたまま主な向きへ押す＝slop を超えてスクロールへつなぐ・つないだ後の惰性はスクロールを流す
        g.down(7500, 1, 500, 450);
        for (int i = 1; i <= 10; i++) g.move(7500 + i * 10, 1, 500, 450 - i * 15);
        int beforeFling = 0;
        for (String e : ev) if (e.startsWith("s")) beforeFling += Integer.parseInt(e.substring(1, e.indexOf(',')));
        eq("p@500,435", ev.get(0), "端で押した分が slop を超えた所で1回だけカーソル（実装の査読 重要3: 効かない距離は slop の分＝1.26 と同じ）");
        g.allUp(7605, 1);
        ok(g.flinging(), "つないだ後も速く離した＝流す");
        t = 7605;
        steps = 0;
        while (g.flingStep(t += 16) && steps < 1000) steps++;
        int all = 0;
        for (String e : ev) if (e.startsWith("s")) all += Integer.parseInt(e.substring(1, e.indexOf(',')));
        ok(beforeFling < 0 && all < beforeFling, "つないだ後の惰性は下へスクロールを流す（" + beforeFling + " → " + all + "）");
        ok(ev.stream().filter(e -> e.startsWith("p@")).count() == 1, "カーソルは1回だけ");
        ev.clear();
        // 端でのもう一方の向きのぶれ: 下の端（cy 375）で主に左へなぞり、指が上へ 2px ずつぶれる＝見る所が横へ動くだけ
        g.down(8000, 1, 600, 300);
        g.move(8010, 1, 580, 298);
        g.move(8020, 1, 480, 296);
        g.move(8030, 1, 380, 294);
        g.allUp(8200, 1);
        eq("[v]", ev.toString(), "端でのぶれは PC へ送らない");
        near(375f, v.cy, "縦は下の端のまま");
        ok(v.cx > 250f, "横は動いた: " + v.cx);
        ev.clear();
        // 拡大中に端の帯から流し始めた触り（scrollNow）: まだカーソルを動かさない
        g.down(8500, 1, 70, 80);
        g.scrollNow();
        g.allUp(8550, 1);
        ok(ev.stream().noneMatch(e -> e.startsWith("p@") || e.startsWith("tap")), "拡大中の流し始めはカーソルも叩きも出ない: " + ev);
        ev.clear();
        // 縦の画面（範囲 500×1000）で横長の画像を 2 倍: 縦は範囲より小さい＝縦のなぞりはすぐスクロール・横は見る所を動かす
        Screen.View pv = new Screen.View();
        pv.size(500, 1000);
        pv.image(1000, 500);   // 収めた倍率 0.5（500×250 で映る）
        pv.pinch(250, 500, 250, 500, 2f);   // 1000×500 で映る＝縦は 1000 に収まる
        final List<String> pe = new ArrayList<>();
        Screen.Gest pg = new Screen.Gest(pv, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                pe.add("tap" + b);
            }

            public void scroll(int vv, int hh) {
                pe.add("s" + vv + "," + hh);
            }

            public void viewChanged() {
                pe.add("v");
            }

            public void point(float x, float y) {
                pe.add("p@" + (int) x + "," + (int) y);
            }
        });
        pg.smooth = false;
        pg.slop = 10;
        pg.step = 60;
        pg.down(8000, 1, 250, 500);
        pg.move(8010, 1, 250, 520);   // 縦は動けない＝着けた所からの 20px のうち slop を超えた 10px をスクロール（20）
        pg.move(8020, 1, 250, 580);   // 下へ 60px＝全部スクロール（120）
        pg.allUp(8200, 1);
        eq("[p@250,520, s20,0, s120,0]", pe.toString(),
                "縦に余白がある向きはすぐスクロール（実装の査読 重要3: 効かない距離は slop の分だけ＝1.26 と同じ・越えた最初の動きを捨てない）");
        near(250f, pv.cy, "縦は真ん中のまま");
        pe.clear();
        pg.down(9000, 1, 250, 500);
        pg.move(9010, 1, 270, 500);   // slop を越えた 10px＝cx 500→490
        pg.move(9020, 1, 370, 500);   // さらに右へ 100px＝見る所が左へ（cx が 100/1 減る）
        pg.allUp(9200, 1);
        eq("[v, v]", pe.toString(), "横は見る所を動かす");
        near(390f, pv.cx, "slop を越えた所から右へ 110px＝cx が 110 減る（倍率 1）");
    }

    /** 指を置いたまま slop の中の小さな MOVE が 8ms ごとに出続けても、LONG_MS で右が出る（MOVE が長押しの監視を止めない）。 */
    static void longHoldMoveTest() {
        final List<String> ev = new ArrayList<>();
        Screen.View v = new Screen.View();
        v.size(1000, 500);
        v.image(1280, 720);
        Screen.Gest g = new Screen.Gest(v, new Screen.Sink() {
            public void tap(float x, float y, char b) {
                ev.add(b + "@" + (int) x + "," + (int) y);
            }

            public void scroll(int vv, int hh) {
                ev.add("s");
            }

            public void viewChanged() {
            }
        });
        g.smooth = false;
        g.slop = 10;
        g.step = 60;
        g.down(0, 1, 100, 100);
        for (int i = 1; i <= 70; i++) {   // 8ms ごとに 1〜2px の震え（slop の中）・MOVE の後に監視（tick）
            g.move(i * 8, 1, 100 + (i % 3), 100 + (i % 2));
            g.tick(i * 8);
            if (i * 8 < Screen.LONG_MS) eq("[]", ev.toString(), "LONG_MS より前は何も（" + i * 8 + "ms）");
        }
        g.up(600, 1);
        eq("[r@100,100]", ev.toString(), "MOVE が出続けても長押し＝右（離しても左は出ない）");
    }

    /** 作り直しで付けた悪い段の印は、1つでも開けた時だけ残す（全段落ち＝段のせいではない）。 */
    static void keepMarksTest() {
        eq(true, io.github.kobaaiapps.waai.core.DecPick.keepMarks(true), "開けた＝落ちた段の印は残す");
        eq(false, io.github.kobaaiapps.waai.core.DecPick.keepMarks(false), "全部落ちた＝この呼びの印は外す");
    }

    /** 向きを留める訳と、答え待ちの長さ。 */
    static void turnTest() {
        int L = io.github.kobaaiapps.waai.core.Turn.LOCK, F = io.github.kobaaiapps.waai.core.Turn.FOLLOW, S = io.github.kobaaiapps.waai.core.Turn.SENSOR;
        eq(S, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, false, false, false, true), "訳が無く回す入＝傾きに従う");
        eq(F, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, false, false, false, false), "訳が無く回す切＝端末の向きに従う");
        eq(L, io.github.kobaaiapps.waai.core.Turn.want(true, false, false, false, false, false, true), "欄に字＝留める");
        eq(L, io.github.kobaaiapps.waai.core.Turn.want(false, true, false, false, false, false, true), "キーボード＝留める");
        eq(L, io.github.kobaaiapps.waai.core.Turn.want(false, false, true, false, false, false, true), "掴んでいる（ドラッグ・両手）＝留める");
        eq(L, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, true, false, false, true), "指が板・帯に乗っている＝留める");
        eq(S, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, false, true, false, true), "1.33: 拡大中も回す（控えて作り直した後に戻す）");
        eq(L, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, false, false, true, true), "札の答え待ち＝留める");
        eq(F, io.github.kobaaiapps.waai.core.Turn.want(false, false, false, false, true, false, false), "1.33: 回す切なら拡大中も端末の向きに従う");
        // 拡大の控えと戻し（回った後の作り直し）
        Screen.View zv = new Screen.View();
        zv.size(2400, 1080);
        zv.image(1600, 1000);
        eq(null, zv.keep(), "拡大していなければ控えない");
        zv.pinch(1200, 540, 1200, 540, 3f);
        zv.panBy(-300, 100);
        float[] zk = zv.keep();
        ok(zk != null && zk.length == 5, "拡大を控える");
        float zcx = zv.cx, zcy = zv.cy, zz = zv.zoom;
        Screen.View zn = new Screen.View();   // 作り直した後（縦長のパネル）
        zn.size(1080, 2400);
        ok(!zn.restore(zk), "絵が来る前は戻さない");
        zn.image(1600, 1000);
        ok(zn.restore(zk), "同じ範囲の絵が来たら戻す");
        ok(Math.abs(zn.zoom - zz) < 1e-3, "倍率を保つ");
        ok(Math.abs(zn.cx - zcx) < 2, "見ていた所の真ん中（横）を保つ");
        eq(500f, zn.cy, "縦長の板で絵の縦が収まる向きは真ん中（clamp）");
        Screen.View zb = new Screen.View();   // 同じ向きへ作り直した時は縦も保つ
        zb.size(2400, 1080);
        zb.image(1600, 1000);
        ok(zb.restore(zk) && Math.abs(zb.cx - zcx) < 2 && Math.abs(zb.cy - zcy) < 2, "同じ向きなら真ん中を縦横とも保つ");
        Screen.View zo = new Screen.View();
        zo.size(2400, 1080);
        zo.image(800, 1000);
        ok(!zo.restore(zk) && !zo.zoomed(), "違う範囲の絵（縦横の比が違う）には戻さない");
        Screen.View zd = new Screen.View();
        zd.size(2400, 1080);
        zd.image(3200, 2000);
        ok(zd.restore(zk) && Math.abs(zd.cx - zcx * 2) < 4, "同じ範囲の大きさ違いの絵（原寸）にも割合で戻す");
        ok(!zd.restore(new float[]{Float.NaN, 0.5f, 0.5f, 1600, 1000}) && !zd.restore(new float[]{2, 0.5f}), "形の違う控えは戻さない");
        eq(false, io.github.kobaaiapps.waai.core.Turn.answerWait(-1, 1000), "送っていない＝待っていない");
        eq(true, io.github.kobaaiapps.waai.core.Turn.answerWait(1000, 1000), "送ったすぐ＝待っている");
        eq(true, io.github.kobaaiapps.waai.core.Turn.answerWait(1000, 1000 + io.github.kobaaiapps.waai.core.Turn.ANSWER_WAIT_MS - 1), "上限の手前＝待っている");
        eq(false, io.github.kobaaiapps.waai.core.Turn.answerWait(1000, 1000 + io.github.kobaaiapps.waai.core.Turn.ANSWER_WAIT_MS), "上限＝もう留めない");
        eq(false, io.github.kobaaiapps.waai.core.Turn.answerWait(5000, 1000), "時計が戻った（あり得ないが）＝留めない");
        // 指が乗っているだけは映している時だけ留める
        eq(true, io.github.kobaaiapps.waai.core.Turn.fingerLocks(true, true), "映している間は指が乗っていれば留める");
        eq(false, io.github.kobaaiapps.waai.core.Turn.fingerLocks(false, true), "トラックパッドの形では指が乗っているだけでは留めない");
        eq(false, io.github.kobaaiapps.waai.core.Turn.fingerLocks(true, false), "指が無ければ留めない");
        eq(true, io.github.kobaaiapps.waai.core.Turn.held(false, true, false, false), "押しまま釦はトラックパッドの形でも留める");
        eq(true, io.github.kobaaiapps.waai.core.Turn.held(false, false, true, false), "釦を押したまま（ドラッグ・両手）はトラックパッドの形でも留める");
        eq(false, io.github.kobaaiapps.waai.core.Turn.held(false, false, false, true), "タッチパッドの指が乗っているだけ（トラックパッドの形）は留めない");
        eq(true, io.github.kobaaiapps.waai.core.Turn.held(true, false, false, true), "映している間はタッチパッドの指でも留める");
        eq(false, io.github.kobaaiapps.waai.core.Turn.held(true, false, false, false), "何も無ければ留めない");
        // 留めている訳の言葉（詳しく・logcat の remote-turn）
        eq(null, io.github.kobaaiapps.waai.core.Turn.why(false, false, false, false, false, false), "訳が無ければ null");
        eq("指がパネルかバーに乗っている", io.github.kobaaiapps.waai.core.Turn.why(false, false, false, true, false, false), "指の訳");
        eq("文字の欄に字が残っている・選択肢の答えを待っている", io.github.kobaaiapps.waai.core.Turn.why(true, false, false, false, false, true), "2つなら・でつなぐ");
        boolean[] f = new boolean[6];
        for (int i = 0; i < 64; i++) {   // want が留める時だけ why が null でない（6つの訳の全部の組で）
            for (int k = 0; k < 6; k++) f[k] = (i >> k & 1) != 0;
            boolean lock = io.github.kobaaiapps.waai.core.Turn.want(f[0], f[1], f[2], f[3], f[4], f[5], true) == L;
            eq(lock, io.github.kobaaiapps.waai.core.Turn.why(f[0], f[1], f[2], f[3], f[4], f[5]) != null, "留める時だけ訳がある " + i);
        }
        // 帯・返事のパネル・書くパネルで打っている間は回す・⚙ の中の欄でキーボードが出ている時だけ留める
        for (int i = 0; i < 8; i++) {   // 3つの訳の全部の組
            boolean ime = (i & 1) != 0, kept = (i & 2) != 0, comp = (i & 4) != 0;
            eq(comp || ime && !kept, io.github.kobaaiapps.waai.core.Turn.typingLocks(ime, kept, comp), "1.39: 打っている事で留めるか " + i);
        }
        eq(false, io.github.kobaaiapps.waai.core.Turn.typingLocks(true, true, false), "1.39: 戻せる欄でキーボード＝留めない");
        eq(true, io.github.kobaaiapps.waai.core.Turn.typingLocks(true, false, false), "1.39: ⚙ の中の欄でキーボード＝留める");
        eq(false, io.github.kobaaiapps.waai.core.Turn.typingLocks(false, true, false), "1.39: 戻せる欄でキーボードが無い＝留めない");
        eq(true, io.github.kobaaiapps.waai.core.Turn.typingLocks(true, true, true), "1.39 査読 重要3: じかに打つ欄で変換の途中＝留める");
        eq(S, io.github.kobaaiapps.waai.core.Turn.want(false, io.github.kobaaiapps.waai.core.Turn.typingLocks(true, true, false), false, false, false, false, true),
                "1.39: 帯の欄で打っている間も傾きに従う");
        // 控えのカーソル: 欄の中へ・逆さは並べ直す・負は終わり
        io.github.kobaaiapps.waai.core.TypeKeep tk = new io.github.kobaaiapps.waai.core.TypeKeep("write", 2, 5, true);
        eq("write", tk.field, "1.39: 書く板の控え");
        eq(null, new io.github.kobaaiapps.waai.core.TypeKeep("settings", 0, 0, true).field, "1.39: 知らない欄は戻さない");
        eq(null, new io.github.kobaaiapps.waai.core.TypeKeep(null, 0, 0, true).field, "1.39: 欄にいなかった");
        eq("2,5", sel(io.github.kobaaiapps.waai.core.TypeKeep.sel(2, 5, 10)), "1.39: カーソルの範囲はそのまま");
        eq("5,10", sel(io.github.kobaaiapps.waai.core.TypeKeep.sel(12, 5, 10)), "1.39: 字より後ろは字の終わり・逆さは並べ直す");
        eq("10,10", sel(io.github.kobaaiapps.waai.core.TypeKeep.sel(-1, -1, 10)), "1.39: カーソルが無ければ終わり");
        eq("0,0", sel(io.github.kobaaiapps.waai.core.TypeKeep.sel(3, 3, 0)), "1.39: 空の欄");
        long K = io.github.kobaaiapps.waai.core.TypeKeep.KEEP_MS;
        eq(true, io.github.kobaaiapps.waai.core.TypeKeep.fresh(1000, 1000), "1.39: 作り直したすぐは戻す");
        eq(true, io.github.kobaaiapps.waai.core.TypeKeep.fresh(1000, 1000 + K - 1), "1.39: 上限の手前は戻す");
        eq(false, io.github.kobaaiapps.waai.core.TypeKeep.fresh(1000, 1000 + K), "1.39: 上限を過ぎたら戻さない");
        eq(false, io.github.kobaaiapps.waai.core.TypeKeep.fresh(5000, 1000), "1.39: 時計が戻ったら戻さない");
    }

    private static String sel(int[] s) {
        return s[0] + "," + s[1];
    }

    /** パネルの描き直しの鍵＝動画の面の画像の番号が進むだけでは同じ・描く物が替われば違う。 */
    static void drawKeyTest() {
        Object a = new Object(), b = new Object(), k = new Object();
        Screen.DrawKey none = new Screen.DrawKey(false, 0, 0, null, null, 0, 0, true, "PC とつながっていません");
        Screen.DrawKey vid = new Screen.DrawKey(true, 1600, 900, null, null, 0, 0, true, null);
        eq(true, Screen.DrawKey.changed(null, vid), "まだ描いていない＝描く");
        eq(false, Screen.DrawKey.changed(vid, new Screen.DrawKey(true, 1600, 900, null, null, 0, 0, true, null)), "動画の番号が進むだけ＝描かない");
        eq(true, Screen.DrawKey.changed(vid, new Screen.DrawKey(true, 1280, 720, null, null, 0, 0, true, null)), "大きさが替わった＝描く");
        eq(true, Screen.DrawKey.changed(vid, none), "絵が消えた＝描く");
        eq(true, Screen.DrawKey.changed(none, vid), "絵が来た＝描く");
        eq(true, Screen.DrawKey.changed(none, new Screen.DrawKey(false, 0, 0, null, null, 0, 0, true, "PC の受け口が古いので映せません")),
                "絵が無い訳が替わった＝描く");
        Screen.DrawKey still = new Screen.DrawKey(true, 1600, 900, a, k, 7, 0, true, null);
        eq(true, Screen.DrawKey.changed(vid, still), "仕上げを初めて描く＝描く");
        eq(false, Screen.DrawKey.changed(still, new Screen.DrawKey(true, 1600, 900, a, k, 7, 0, true, null)), "同じ仕上げ・同じ穴＝描かない");
        eq(true, Screen.DrawKey.changed(still, new Screen.DrawKey(true, 1600, 900, a, new Object(), 7, 0, true, null)), "穴が替わった＝描く");
        eq(true, Screen.DrawKey.changed(still, new Screen.DrawKey(true, 1600, 900, b, k, 8, 0, true, null)), "仕上げの bm が替わった＝描く");
        eq(true, Screen.DrawKey.changed(still, vid), "仕上げが外れて動画だけ＝描く");
        Screen.DrawKey jpg = new Screen.DrawKey(true, 1280, 720, a, null, 0, 41, false, null);
        eq(true, Screen.DrawKey.changed(jpg, new Screen.DrawKey(true, 1280, 720, a, null, 0, 42, false, null)),
                "JPEG の道＝同じ入れ物でも次の絵は描く（bm は 3 枚で使い回す）");
        eq(true, Screen.DrawKey.changed(vid, new Screen.DrawKey(true, 1600, 900, null, null, 0, 0, false, null)), "動画の面が消えた＝描く");
        eq(true, vid.equals(new Screen.DrawKey(true, 1600, 900, null, null, 0, 0, true, null))
                && vid.hashCode() == new Screen.DrawKey(true, 1600, 900, null, null, 0, 0, true, null).hashCode(), "同じ鍵は hashCode も同じ");
    }

    /** 拡大中は見ている範囲だけ＝頼む範囲・落ち着き・view の r・roi の行・切った画像の所と叩く位置。 */
    static void roiTest() {
        Screen.View v = new Screen.View();
        v.size(2000, 1000);
        v.image(1920, 1080);   // パネル 2000×1000 に 16:9 の画像＝高さで収まる（fit 0.926）
        eq(null, Screen.roiWant(v), "拡大していない＝頼まない");
        v.pinch(1000, 500, 1000, 500, 1.1f);
        eq(null, Screen.roiWant(v), "1.1 倍（段の 1.19 に届かない）＝頼まない");
        v.pinch(1000, 500, 1000, 500, 2f / 1.1f);   // 2 倍・真ん中
        int[] r = Screen.roiWant(v);
        // 2 倍で見えるのは 幅 2000/(0.926*2)=1080px（全体の 0.5625）・高さ 540px（0.5）→ 余白で 1.5 倍＝0.84375・0.75
        ok(r != null && r[2] == 8438 && r[3] == 7500, "2 倍の範囲の大きさ " + Arrays.toString(r));
        ok(r[0] == 781 && r[1] == 1250, "真ん中に置く " + Arrays.toString(r));
        v.pinch(1000, 500, 1000, 500, 1.1f);   // 2.2 倍＝段は 2 のまま＝大きさは同じ
        int[] r2 = Screen.roiWant(v);
        eq(r[2] + "x" + r[3], r2[2] + "x" + r2[3], "段の間の拡大では大きさを替えない（PC の作り手を作り直さない）");
        v.panBy(-5000, -5000);   // 右下の端へ
        int[] r3 = Screen.roiWant(v);
        ok(r3[0] + r3[2] == Screen.ROI_UNIT && r3[1] + r3[3] == Screen.ROI_UNIT, "端では全体の中に収める " + Arrays.toString(r3));
        v.pinch(1000, 500, 1000, 500, 3f);   // 6 倍（上限）
        int[] r4 = Screen.roiWant(v);
        // 6 倍は段の 5.66 倍で見える幅 0.199・高さ 0.177 → 余白で 1.5 倍
        ok(r4[2] == 2984 && r4[3] == 2652, "大きく拡大すると範囲は小さい " + Arrays.toString(r4));
        // 落ち着き: 広げる・始めるはすぐ・小さくするのは 400ms 同じ大きさが続いてから（その間は前の大きさで真ん中だけ追う）
        Screen.RoiHold hold = new Screen.RoiHold();
        eq("[1000, 1000, 5000, 5000]", Arrays.toString(hold.next(new int[]{1000, 1000, 5000, 5000}, 0)), "始めはすぐ");
        eq("[2000, 2000, 5000, 5000]", Arrays.toString(hold.next(new int[]{3000, 3000, 3000, 3000}, 100)), "小さくするのは待つ（真ん中は追う）");
        ok(hold.shrinking(), "小さくするのを待っている（止まった画面でも待ち終えたら言い直す）");
        eq("[2000, 2000, 5000, 5000]", Arrays.toString(hold.next(new int[]{3000, 3000, 3000, 3000}, 450)), "まだ 350ms");
        eq("[3000, 3000, 3000, 3000]", Arrays.toString(hold.next(new int[]{3000, 3000, 3000, 3000}, 500)), "400ms 続いた＝小さく");
        ok(!hold.shrinking(), "待ち終えた");
        eq("[0, 0, 8000, 8000]", Arrays.toString(hold.next(new int[]{0, 0, 8000, 8000}, 510)), "広げるのはすぐ（見える所を欠かさない）");
        eq("[0, 2000, 8000, 8000]", Arrays.toString(hold.next(new int[]{0, 2000, 8000, 8000}, 520)), "同じ大きさで動かすのはすぐ");
        eq(null, hold.next(null, 530), "拡大をやめた＝すぐ頼まない");
        eq("[100, 100, 4000, 4000]", Arrays.toString(hold.next(new int[]{100, 100, 4000, 4000}, 540)), "また始めはすぐ");
        // view の r と最後の値（6つ目の印の並びの有る形・無い形・k と7つ目の有る形）
        int[] q = {781, 1250, 8438, 7500};
        eq("view 5 app 80 1600 v r 781,1250,8438,7500", Screen.view(5, "app", 2, "v", 0, false, false, 0, false, 0, q), "印の無い形は r だけ");
        eq("view 5 app 80 1600 v wr 781,1250,8438,7500", Screen.view(5, "app", 2, "v", 0, true, false, 0, false, 0, q), "w の後に r");
        eq("view 5 app 80 1600 vk wskr 9 781,1250,8438,7500", Screen.view(5, "app", 2, "vk", 0, true, true, 0, true, 9, q), "k の7つ目の後に範囲");
        eq("view 5 app 80 1600 v ws", Screen.view(5, "app", 2, "v", 0, true, true, 0, false, 0, null), "範囲が無ければ今まで通り");
        eq("view 5 app 80 1600", Screen.view(5, "app", 2, null, 0, false, false, 0, false, 0, q), "JPEG（動画でない）には付けない");
        // roi の行
        Screen.Roi ro = Screen.roi("roi 12 1920 1080 480 270 960 540");
        ok(ro != null && ro.fid == 12 && ro.fw == 1920 && ro.fh == 1080 && ro.x == 480 && ro.y == 270 && ro.w == 960 && ro.h == 540, "roi の行");
        for (String bad : new String[]{"roi 12 1920 1080 480 270 960", "roi 12 1920 1080 1000 270 960 540", "roi 12 1920 1080 0 0 0 540",
                "roi x 1920 1080 0 0 960 540", "roi 12 1920 1080 -1 0 960 540", "roi 12 0 1080 0 0 960 540", "rot 12 1920 1080 0 0 960 540",
                "roi 12 1920 1080 0 600 960 540 1"}) {
            eq(null, Screen.roi(bad), "形の違う roi は読み飛ばす: " + bad);
        }
        eq("[0.25, 0.25, 0.75, 0.75]", Arrays.toString(ro.frac()), "全体の中の割合");
        eq("[100.0, 50.0, 300.0, 150.0]", Arrays.toString(ro.dst(new float[]{0, 0, 400, 200})), "全体を 400×200 に描く時の所");
        // 叩く位置: 全体の (960, 540) は、960×540 の切った画像（原寸）の (480, 270)・縮めた 640×360 の画像なら (320, 180)
        eq("[480, 270]", Arrays.toString(ro.toFrame(960, 540, 960, 540)), "原寸の切った絵の上");
        eq("[320, 180]", Arrays.toString(ro.toFrame(960, 540, 640, 360)), "縮めた切った絵の上");
        eq("[959, 539]", Arrays.toString(ro.toFrame(1439, 809, 960, 540)), "右下の端の点");
        eq(null, ro.toFrame(479, 540, 960, 540), "切った所の外（範囲が追いつく前）は押さない");
        eq(null, ro.toFrame(1440, 540, 960, 540), "右の外も押さない");
        ok(ro.sameArea(Screen.roi("roi 13 1920 1080 480 270 960 540")) && !ro.sameArea(Screen.roi("roi 13 1920 1080 482 270 960 540")),
                "同じ所か（番号は見ない）");
        // パネルの描き直しの鍵: 仕上げを描く時だけ切った所を見る
        Object bm = new Object(), k = new Object();
        Screen.Roi other = Screen.roi("roi 13 1920 1080 482 270 960 540");
        eq(true, Screen.DrawKey.changed(new Screen.DrawKey(true, 1920, 1080, bm, k, 7, 0, true, null, ro),
                new Screen.DrawKey(true, 1920, 1080, bm, k, 7, 0, true, null, other)), "仕上げの所が動いた＝描く");
        eq(false, Screen.DrawKey.changed(new Screen.DrawKey(true, 1920, 1080, bm, k, 7, 0, true, null, ro),
                new Screen.DrawKey(true, 1920, 1080, bm, k, 7, 0, true, null, Screen.roi("roi 14 1920 1080 480 270 960 540"))),
                "仕上げの所が同じ（絵の番号だけ進む）＝描かない");
        eq(false, Screen.DrawKey.changed(new Screen.DrawKey(true, 1920, 1080, null, null, 0, 0, true, null, ro),
                new Screen.DrawKey(true, 1920, 1080, null, null, 0, 0, true, null, other)), "動画の面だけ＝面が自分で置く（板は描かない）");
    }

    /** move の行・動いている扱いの長さ・Dim に busy で渡すと数えが止まる。 */
    static void moveTest() {
        eq(12L, Screen.move("move 12"), "move の行");
        eq(-1L, Screen.move("move"), "番号が無い");
        eq(-1L, Screen.move("move 1 2"), "余計な値");
        eq(-1L, Screen.move("moved 12"), "違う語");
        ok(!Screen.moving(0, 5000), "まだ一度も来ていない");
        ok(Screen.moving(1000, 1000) && Screen.moving(1000, 3999), "来てから 3 秒は動いている");
        ok(!Screen.moving(1000, 4000), "3 秒たてば止まった扱い");
        // PC が 1 秒ごとに move を言う間は暗くならず、止まって 2 分で暗くなる（Dim の数えは busy の最後から）
        Dim d = new Dim();
        d.after = 120000;
        d.wake(0);
        long last = 0;
        for (long t = 1000; t <= 600000; t += 1000) {
            if (t <= 300000 && t % 1000 == 0) last = t;   // 5 分の間 動いている
            ok(!d.tick(t, Screen.moving(last, t)), "動いている間は暗くしない " + t);
            if (t >= 302000) break;
        }
        boolean dark = false;
        long at = 0;
        for (long t = 303000; t <= 600000 && !dark; t += 1000) {
            dark = d.tick(t, Screen.moving(last, t));
            at = t;
        }
        ok(dark && at >= 300000 + Screen.MOVE_HOLD_MS + 120000 - 1000 && at <= 300000 + Screen.MOVE_HOLD_MS + 120000 + 1000,
                "止まってから 2 分で暗くなる " + at);
    }

    /** 仕上げの穴＝keep の行の読み・穴の四角・どの仕上げを見せるか・view の k と7つ目。 */
    static void keepTest() {
        // 行の読み
        Screen.Keep k = Screen.keep("keep 12 10 1600 900 32 0-2,51,1449");
        ok(k != null && k.fid == 12 && k.sid == 10 && k.ow == 1600 && k.oh == 900 && k.tile == 32, "keep の行");
        eq("[0, 1, 2, 51, 1449]", Arrays.toString(k.tiles), "範囲を広げる");
        eq(50, k.cols(), "1600 を 32 で切ると 50 列");
        eq(29, k.rows(), "900 は 29 段（端の段は 4px）");
        eq(0, Screen.keep("keep 10 10 1600 900 32 -").tiles.length, "穴なし");
        for (String bad : new String[]{"keep 12 10 1600 900 32", "keep 12 13 1600 900 32 -", "keep 12 0 1600 900 32 -",
                "keep 12 10 1600 900 32 1450", "keep 12 10 1600 900 32 5,3", "keep 12 10 1600 900 32 3,3", "keep 12 10 1600 900 32 4-2",
                "keep 12 10 8 900 32 -", "keep 12 10 1600 900 4 -", "keep 12 10 5000 900 32 -", "keep x 10 1600 900 32 -",
                "keep 12 10 1600 900 32 a", "keep 12 10 1600 900 32 1,", "keep 12 10 1600 900 32 -1", "kept 12 10 1600 900 32 -"}) {
            eq(null, Screen.keep(bad), "形の違う keep は読み飛ばす: " + bad);
        }
        // 穴の四角: 1600×900 の画像を 800×450 に描く（半分）。マス 0〜2 は1つの四角・マス 51（2段目の 2列目）は別・1px 広げて外へ丸める
        float[] hr = Screen.holeRects(Screen.keep("keep 12 10 1600 900 32 0-2,51"), new float[]{100, 50, 900, 500});
        eq(8, hr.length, "横に続く升は1つ・別の段は別の四角");
        eq("[100.0, 50.0, 149.0, 67.0]", Arrays.toString(Arrays.copyOfRange(hr, 0, 4)), "升 0〜2（0〜97px→半分・外へ丸め・左上は 0 で止める）");
        eq("[115.0, 65.0, 133.0, 83.0]", Arrays.toString(Arrays.copyOfRange(hr, 4, 8)), "升 51（31〜65px×31〜65px→半分＋左上 100,50）");
        float[] edge = Screen.holeRects(Screen.keep("keep 12 10 1600 900 32 1449"), new float[]{0, 0, 1600, 900});
        eq("[1567.0, 895.0, 1600.0, 900.0]", Arrays.toString(edge), "右下の端の升は絵の端で止める（4px の段）");
        eq(0, Screen.holeRects(Screen.keep("keep 12 10 1600 900 32 -"), new float[]{0, 0, 1600, 900}).length, "穴なし");
        // どの仕上げを見せるか
        eq(Screen.PICK_READY, Screen.pickStill(0, 10, 12, new long[]{10}), "開き終えた仕上げの keep が付いた絵＝替える");
        eq(Screen.PICK_CUR, Screen.pickStill(10, 0, 12, new long[]{10}), "今の仕上げの keep＝続ける");
        eq(Screen.PICK_CUR, Screen.pickStill(10, 0, 22, new long[]{10, 20}), "撮り直しの最中（新しい方を開いている）は古い方を見せ続ける（査読 重要A）");
        eq(Screen.PICK_READY, Screen.pickStill(10, 20, 22, new long[]{10, 20}), "新しい方を開き終えた＝替える");
        eq(Screen.PICK_NONE, Screen.pickStill(10, 0, 13, null), "keep の無い後の絵＝外す");
        eq(Screen.PICK_NONE, Screen.pickStill(10, 0, 13, new long[]{11}), "別の仕上げの keep だけ＝外す");
        eq(Screen.PICK_SAME, Screen.pickStill(10, 0, 9, null), "仕上げより前に並んだ古い絵＝そのまま");
        eq(Screen.PICK_SAME, Screen.pickStill(0, 10, 9, null), "開き終えた仕上げより前の絵＝そのまま（ready は残す）");
        eq(Screen.PICK_NONE, Screen.pickStill(0, 0, 9, null), "仕上げが無い＝動画だけ");
        ok(Screen.readyGone(10, 12, new long[]{8}) && !Screen.readyGone(10, 12, new long[]{10}) && !Screen.readyGone(10, 9, null)
                && !Screen.readyGone(0, 12, null), "開き終えた仕上げを捨てるのは、後の絵にその keep が無い時だけ");
        // view: k と7つ目は keep のサーバー・仕上げ・動画の時だけ
        eq("view 5 app 80 1600 v sk 0", Screen.view(5, "app", 2, "v", 0, false, true, 0, true, 0), "k と7つ目（見せていない＝0）");
        eq("view 5 app 80 1600 v wsk 42", Screen.view(5, "app", 2, "v", 0, true, true, 0, true, 42), "Wi-Fi・見せている仕上げ 42");
        eq("view 5 app 80 1600 v s", Screen.view(5, "app", 2, "v", 0, false, true, 0, false, 42), "keep の受け口でなければ今まで通り");
        eq("view 5 app 80 1600 v", Screen.view(5, "app", 2, "v", 0, false, false, 0, true, 42), "仕上げが切なら k も付けない");
        eq("view 5 app 80 1600", Screen.view(5, "app", 2, null, 0, false, true, 0, true, 42), "動画でなければ付けない");
        // s を言うのは USB・拠点の網の住所・Wi-Fi にいる・サーバーが slowstill の時だけ
        ok(Screen.askStill(true, true, true, true, false, false), "USB は言う");
        ok(Screen.askStill(true, true, false, false, false, false), "工場の網の住所（Tailscale でない）は言う（Wi-Fi に印が無くても）");
        ok(Screen.askStill(true, true, false, true, true, false), "Tailscale でも Wi-Fi にいれば言う");
        ok(!Screen.askStill(true, true, false, true, false, false), "モバイルで古い受け口（slowstill なし）は言わない＝重い1枚を頼まない");
        ok(Screen.askStill(true, true, false, true, false, true), "モバイルでも受け口が slowstill を言えば言う");
        ok(!Screen.askStill(false, true, true, false, true, true), "⚙ が切なら言わない");
        ok(!Screen.askStill(true, false, true, false, true, true), "受け口が still を言わなければ言わない");
        ok(io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf screen h264 net still keep slowstill big " + "0".repeat(64)).contains("slowstill"),
                "caps の slowstill");
        ok(!io.github.kobaaiapps.waai.core.Link.capsForTest("caps wheelf screen h264 net still keep big " + "0".repeat(64)).contains("slowstill"),
                "1.26.1 の受け口は slowstill を言わない（still と取り違えない）");
        // なぞり1回の量のまとめ（最初・中央・最大・中央の 1.6 倍を越えた回）
        Screen.ScrollStats ss = new Screen.ScrollStats();
        ss.add(46);
        ss.add(18);
        eq(null, ss.summary(), "2回までは書かない");
        for (int a : new int[]{18, 17, 17, 27, 36, 23}) ss.add(a);
        eq("scroll-sum n=8 sum=202 first=46 med=23 max=46 spikes=1", ss.summary(), "X7 の速い払いの並び（中央 23 の 1.6 倍＝36.8 を越えたのは 46 だけ）");
        ss.reset();
        eq(null, ss.summary(), "空に戻す");
    }

    // ---- 相手の PC を複数持って替える（PcStore・道の選び・前の接続の知らせを捨てる）

    static PcStore.Pc pc(String id, String label) {
        return new PcStore.Pc(id, label, "zf5", "ab".repeat(32), 18777, "cd".repeat(32), "10.0.41.6", "100.127.255.108", null);
    }

    static void pcs() throws Exception {
        // カードの形
        ok(PcStore.valid(pc("pc-bravo", "加工")), "日本語の短い名前・正しい形");
        ok(!PcStore.valid(pc("main", "開発")), "main は札にしない（開発端末は pair の設定）");
        ok(!PcStore.valid(pc("Bravo", "加工")), "id は小文字の英数と -");
        ok(!PcStore.valid(pc("a;reboot", "加工")), "id に記号を入れない");
        ok(!PcStore.valid(pc("pc-bravo", "長すぎる名前")), "短い名前は 4 字まで");
        ok(!PcStore.valid(pc("pc-bravo", "a b")), "短い名前に空白を入れない");
        ok(!PcStore.valid(pc("pc-bravo", "")), "短い名前は空にしない");
        ok(!PcStore.valid(new PcStore.Pc("x", "加", "zf5", "00", 18777, "cd".repeat(32), null, null, null)), "鍵は 64 桁");
        ok(!PcStore.valid(new PcStore.Pc("x", "加", "zf5", "ab".repeat(32), 18777, "cd".repeat(32), "1.2.3.4; rm", null, null)), "住所の形");
        // 書く・読む（壊れた行は捨てる・同じ id は後の物・多すぎる分は捨てて前を失わない）
        List<PcStore.Pc> l = new ArrayList<>();
        l = PcStore.upsert(l, pc("pc-bravo", "加工"));
        l = PcStore.upsert(l, pc("pc-charlie", "自宅").withAddrs("wifi=10.0.132.4;ts=100.127.255.21"));
        String saved = PcStore.save(l);
        List<PcStore.Pc> back = PcStore.load(saved + "\nこわれた行\n" + "x|y");
        eq("[pc-bravo, pc-charlie]", PcStore.ids(back).subList(1, 3).toString(), "読み直せる（壊れた行は捨てる）");
        eq("main", PcStore.ids(back).get(0), "並びはいつも開発端末が先");
        eq("自宅", PcStore.find(back, "pc-charlie").label, "短い名前（base64）");
        eq("wifi=10.0.132.4;ts=100.127.255.21", PcStore.find(back, "pc-charlie").addrs, "知らせた住所");
        List<PcStore.Pc> many = new ArrayList<>();
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < PcStore.MAX_PCS + 3; i++) {
            List<PcStore.Pc> n2 = PcStore.upsert(many, pc("pc" + i, "P" + i));
            if (n2 != null) many = n2;
            sb.append(sb.length() > 0 ? "\n" : "").append(PcStore.save(java.util.Collections.singletonList(pc("pc" + i, "P" + i))));
        }
        eq(PcStore.MAX_PCS, many.size(), "upsert は MAX_PCS まで");
        eq(PcStore.MAX_PCS, PcStore.load(sb.toString()).size(), "多すぎる行を読んでも前の分を失わない（null にしない）");
        eq(1, PcStore.remove(back, "pc-bravo").size(), "消す");
        eq(2, PcStore.remove(back, "nai").size(), "無い id を消しても変わらない");
        // 住所の候補: pair の時の Tailscale を持つ（まだ一度もつながっていなくても家・外から）
        eq("[ts=100.127.255.108]", PcStore.told(pc("pc-bravo", "加工")).toString(), "札の Tailscale の住所");
        PcStore.Pc home = new PcStore.Pc("pc-charlie", "自宅", "zf5", "ab".repeat(32), 18777, "cd".repeat(32), "10.0.132.4", "100.127.255.21",
                "wifi=10.0.132.4;ts=100.127.255.21");
        eq("[wifi=10.0.132.4, ts=100.127.255.21]", PcStore.told(home).toString(), "知らせた住所に同じ Tailscale は足さない");
        eq("[wifi=10.0.132.4, ts=100.127.255.21]", Addrs.order(PcStore.told(home), home.pc, "10.0.41.22", true, true).toString(),
                "自宅メインPC（VPN の向こうの 10.0.132.4）も網の道の候補");
        eq("[wifi=10.0.41.6, ts=100.127.255.108]", Addrs.order(PcStore.told(pc("pc-bravo", "加工")), "10.0.41.6", "10.0.41.22", true, true).toString(),
                "工場の網の住所 → Tailscale の順");
        PcStore.show(null, java.util.Collections.<PcStore.Pc>emptyList());
        eq("1", PcStore.mark(null), "名前の分からない1台目の丸の字（1.31）");
        eq("加", PcStore.mark(pc("pc-bravo", "加工")), "丸の字は短い名前の頭");
        eq("𠮷", PcStore.mark(pc("x", "𠮷野")), "丸の字は1字（サロゲートの対も割らない）");

        // 道の選び（致1）: PC でない PC には USB・Bluetooth で送らない（固定でも・Bluetooth がつながっていても）
        Router r = new Router();
        Router.Status o = st(false, true, true);
        o.otherPc = true;
        eq(Out.Route.WIFI, r.decide(0, Router.Mode.AUTO, o), "ほかの PC は網の道から");
        eq(Out.Route.WIFI, r.decide(60000, Router.Mode.AUTO, o), "網の道がつながらなくても Bluetooth・USB へ降りない");
        Router.Status op = st(true, true, true);
        op.otherPc = true;
        op.usbProbe = true;
        eq(Out.Route.WIFI, r.decide(70000, Router.Mode.AUTO, op), "USB に届いても上がらない（USB は開発端末）");
        Router rf = new Router();
        Router.Status of = st(false, true, true);
        of.otherPc = true;
        eq(Out.Route.WIFI, rf.decide(0, Router.Mode.BT, of), "Bluetooth に固定でもほかの PC は網の道");
        eq(Out.Route.WIFI, rf.decide(1000, Router.Mode.USB, of), "USB に固定でもほかの PC は網の道");
        ok(rf.why().contains("届かない"), "訳（" + rf.why() + "）");   // 「PC の時だけ」→「この PC へ届かない」
        Router.Status nw = st(false, false, true);
        nw.otherPc = true;
        eq(Out.Route.WIFI, new Router().decide(0, Router.Mode.AUTO, nw), "網の候補が無くても USB では待たない");
        // PC の Bluetooth でつながっている途中で相手を替えた＝押していてもすぐ網の道（前の道は PC）
        Router rb = new Router();
        Router.Status m = st(false, true, true);
        rb.decide(0, Router.Mode.BT, m);
        Router.Status busy = st(true, true, true);
        busy.otherPc = true;
        busy.held = true;
        busy.lastTouch = 99000;
        eq(Out.Route.WIFI, rb.decide(100000, Router.Mode.AUTO, busy), "押したままでも Bluetooth に残らない");
        // reset: 前の PC の締め出し・今の道を忘れる
        Router rr = new Router();
        rr.decide(0, Router.Mode.AUTO, st(false, true, true));
        rr.decide(5000, Router.Mode.AUTO, st(false, true, true));
        rr.decide(11000, Router.Mode.AUTO, st(false, true, true));
        rr.decide(12000, Router.Mode.AUTO, st(true, true, true));
        ok(rr.wifiBad(13000, st(true, true, true)), "前の PC で Wi-Fi を締め出した");
        rr.reset();
        ok(!rr.wifiBad(13000, st(true, true, true)), "相手を替えたら締め出しを忘れる");
        eq(Out.Route.USB, rr.decide(13000, Router.Mode.AUTO, st(false, true, true)), "替えた後は頭から（開発端末なら USB から）");

        // つなぐ担当: stop は知らせの途中を待ち、その後は前の接続の行を知らせない
        linkDeliver();
        linkLat();
    }

    /** 指から画像までの通し測り（書いた行の時刻を覚え、サーバーの lat の行と結ぶ・形の違う lat は読み飛ばす）。 */
    static void linkLat() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i * 3 + 1);
        final String nonce = "fedcba9876543210fedcba9876543210";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final java.util.concurrent.LinkedBlockingQueue<long[]> got = new java.util.concurrent.LinkedBlockingQueue<>();
        final java.util.concurrent.LinkedBlockingQueue<Screen.Keep> keeps = new java.util.concurrent.LinkedBlockingQueue<>();
        final Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("t", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "f7";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void lat(long fid, long seq, int waitMs, int pcMs, long sentNanos) {
                got.add(new long[]{fid, seq, waitMs, pcMs, sentNanos});
            }

            public void keep(Screen.Keep k) {
                keeps.add(k);
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "つなぐと hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "印付きの ping（1 行目）");
        String okBody = "ok 1";
        cur[0].feed((okBody + " " + Proto.sign(key, "S\n" + nonce, okBody) + "\n").getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.UP, "つながった");
        long before = System.nanoTime();
        ok(link.send("click l"), "入力を送る");
        String sent = fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS);
        ok(sent != null && sent.startsWith("f7 2 ") && sent.contains(" click l "), "2 行目が入力: " + sent);
        ok(link.sentAt(2) >= before, "書いた時刻を覚える");
        eq(-1L, link.sentAt(3), "まだ書いていない行は -1");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"lat 7 2 15 30", "lat 8 x 1 2", "lat 9 999 4 5"})
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long[] a = got.poll(3, java.util.concurrent.TimeUnit.SECONDS);
        ok(a != null && a[0] == 7 && a[1] == 2 && a[2] == 15 && a[3] == 30 && a[4] == link.sentAt(2), "lat を書いた時刻と結ぶ");
        long[] b = got.poll(3, java.util.concurrent.TimeUnit.SECONDS);
        ok(b != null && b[0] == 9 && b[4] == -1, "形の違う lat は読み飛ばし（切らない）・知らない行は -1");
        eq(Link.State.UP, link.state(), "測りの行でつながりは切らない");
        // keep の行（署名付き）は受け手へ・形の違う物は読み飛ばし（切らない）
        StringBuilder kw = new StringBuilder();
        for (String body : new String[]{"keep 12 10 1600 900 32 0-2,1449", "keep 13 14 1600 900 32 -", "keep 14 10 1600 900 32 -"})
            kw.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(kw.toString().getBytes(StandardCharsets.UTF_8));
        Screen.Keep k1 = keeps.poll(3, java.util.concurrent.TimeUnit.SECONDS), k2 = keeps.poll(3, java.util.concurrent.TimeUnit.SECONDS);
        ok(k1 != null && k1.fid == 12 && k1.sid == 10 && Arrays.toString(k1.tiles).equals("[0, 1, 2, 1449]"), "keep を受け手へ");
        ok(k2 != null && k2.fid == 14 && k2.tiles.length == 0, "仕上げが絵より後の keep は読み飛ばし（次の正しい行は届く）");
        eq(Link.State.UP, link.state(), "keep の行でつながりは切らない");
        cur[0].feed(("lat 10 2 1 1 " + "0".repeat(64) + "\n").getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "印の違う lat は偽の受け口＝切る");
        link.stop();
    }

    static void linkDeliver() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i * 7);
        final String nonce = "0123456789abcdef0123456789abcdef";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        final java.util.concurrent.CountDownLatch inside = new java.util.concurrent.CountDownLatch(1), let = new java.util.concurrent.CountDownLatch(1);
        final boolean[] stopped = {false}, late = {false};
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("t", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "zf5";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void choices(Choice c) {
                synchronized (stopped) {
                    if (stopped[0]) late[0] = true;
                }
                synchronized (got) {
                    got.add("choices " + c.id);
                }
                inside.countDown();
                try {
                    let.await(5, java.util.concurrent.TimeUnit.SECONDS);   // 知らせの途中（画面へ渡している最中）
                } catch (InterruptedException ignored) {
                }
            }

            public void addrs(List<Addrs.Cand> told) {
                synchronized (stopped) {
                    if (stopped[0]) late[0] = true;
                }
                synchronized (got) {
                    got.add("addrs " + told);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "つなぐと hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "印付きの ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "choices 5 wrap_up 1700000000000 . " + b64("進める？") + " " + b64("はい")})
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        ok(inside.await(3, java.util.concurrent.TimeUnit.SECONDS), "札を知らせている途中");
        Thread t = new Thread(new Runnable() {
            public void run() {
                link.stop();
                synchronized (stopped) {
                    stopped[0] = true;
                }
            }
        });
        t.start();
        Thread.sleep(200);
        synchronized (stopped) {
            ok(!stopped[0], "stop は知らせの途中を待つ（相手を替えた後に前の PC の札が届かない）");
        }
        String body2 = "addrs wifi=10.0.41.99", body3 = "choices 6 wrap_up 1700000000001 . " + b64("次？") + " " + b64("はい");
        cur[0].feed((body2 + " " + Proto.sign(key, "S\n" + nonce, body2) + "\n" + body3 + " " + Proto.sign(key, "S\n" + nonce, body3) + "\n")
                .getBytes(StandardCharsets.UTF_8));
        let.countDown();
        t.join(3000);
        synchronized (stopped) {
            ok(stopped[0], "知らせが終われば stop は返る");
        }
        Thread.sleep(300);
        synchronized (stopped) {
            ok(!late[0], "stop が返った後は前の接続の住所・札を1つも知らせない（stop を待たせた間に届いた分は前の PC の物として先に済む）");
        }
        synchronized (got) {
            ok(got.get(0).equals("choices 5") && !got.contains("choices 6") || got.indexOf("choices 6") > 0, "順は崩さない: " + got);
        }
        eq(Link.State.DOWN, link.state(), "止めた後は DOWN");
    }

    // ---- PC の音

    static void audio130() throws Exception {
        audioHead();
        audioForm();
        audioChoke();
        audioJit();
        linkAudio();
        v173();   // マルチモニター（切り替え式）
        v174();   // 映す間の隅のボタンをカメラの穴の帯へ 1 列
    }

    /** 帯のボタンが帯の中・穴（＋間）に重ならない・大きさと間が下限より小さくない・上から順。 */
    static void holeColOk(int[][] r, int[] band, int[][] holes, float d, String what) {
        ok(r != null, what + ": 入る");
        if (r == null) return;   // 入らなかった時に残りの試験を止めない
        int sMin = Math.round(Screen.HOLE_MIN_DP * d), gMin = Math.round(Screen.HOLE_GAP_MIN_DP * d), around = Math.round(Screen.HOLE_AROUND_DP * d);
        // 44dp 未満の時は小さい形の下限（35dp・間 7dp）まで
        boolean small = r[0][2] - r[0][0] < sMin;
        if (small) {
            sMin = Math.round(Screen.HOLE_SMALL_MIN_DP * d);
            gMin = Math.round(Screen.HOLE_SMALL_GAP_MIN_DP * d);
        }
        for (int i = 0; i < r.length; i++) {
            int[] b = r[i];
            ok(b[0] >= band[0] && b[2] <= band[2] && b[1] >= band[1] && b[3] <= band[3], what + ": " + i + " が帯の中");
            ok(b[2] - b[0] >= sMin && b[3] - b[1] == b[2] - b[0], what + ": " + i + " は下限以上の正方形");
            ok(b[2] - b[0] == r[0][2] - r[0][0], what + ": " + i + " は同じ大きさ");
            if (i > 0) ok(b[1] - r[i - 1][3] >= gMin, what + ": " + i + " の上の間は下限以上");
            for (int[] h : holes) ok(b[3] <= h[1] - around || b[1] >= h[3] + around, what + ": " + i + " は穴を避ける");
        }
    }

    static void v174() {
        // スマホの数（横・右に穴）: 2.6px/dp・帯の幅 130px（50dp）・長さ 1220px・角の丸みで上下 31px 内・穴 y577–643
        float x7 = 2.6f;
        int[] band = {2582, 31, 2712, 1189};
        int[][] hole = {{2582, 577, 2712, 643}};
        int[][] r = Screen.holeCol(band, hole, x7, 8);
        holeColOk(r, band, hole, x7, "X7 右・8 個");
        eq(8, r.length, "X7: 8 個");
        eq(114, r[0][2] - r[0][0], "X7: 帯の幅に入る 52dp は無い＝44dp（114px）");
        eq(26, r[1][1] - r[0][3], "X7: 間 10dp（26px）");
        ok(r[3][3] <= 577 && r[4][1] >= 643, "X7: 穴の上に 4 つ・下に 4 つ");
        eq(2582 + 8, r[0][0], "X7: 帯の幅の真ん中（左右 8px）");
        eq(31, r[0][1], "X7: 一番上は角の丸みの内から");
        // ボタンは角の丸いカード（Style.RADIUS 20dp・44dp なら丸みは 22dp まで）＝見える形は画面の角（半径 104px）の中に収まる
        // （ボタンの角の丸の中心から画面の角の丸の中心まで＋ボタンの丸み ≦ 画面の丸み）。上のボタンも下のボタンも（上下は同じ形）
        int R = 104, rb = Math.min(Math.round(20 * x7), (r[0][2] - r[0][0]) / 2), e0 = 2712 - r[0][2];
        double cx = R - (e0 + rb), cy = R - (r[0][1] + rb);
        ok(Math.hypot(Math.max(0, cx), Math.max(0, cy)) + rb <= R, "X7: 一番上の釦の見える形は画面の角の中");
        double cyB = R - ((1220 - r[7][3]) + rb);
        ok(Math.hypot(Math.max(0, cx), Math.max(0, cyB)) + rb <= R, "X7: 一番下の釦の見える形も画面の角の中");
        // 180 度回した（左に穴・パネルの使える範囲の座標＝帯は負の x）
        int[] bandL = {-130, 0, 0, 1158};
        int[][] holeL = {{-130, 546, 0, 612}};
        int[][] rl = Screen.holeCol(bandL, holeL, x7, 8);
        holeColOk(rl, bandL, holeL, x7, "X7 左・8 個");
        eq(-130 + 8, rl[0][0], "X7 左: 帯の幅の真ん中");
        // 画面替えのボタンが無い（7 個）＝穴の上 4・下 3
        int[][] r7 = Screen.holeCol(band, hole, x7, 7);
        holeColOk(r7, band, hole, x7, "X7 7 個");
        ok(r7[3][3] <= 577 && r7[4][1] >= 643, "X7 7 個: 上に 4 つ・穴の下から 3 つ");
        // 余りは 2px（穴の上 31〜567px に 4×114＋3×26＝534px）・下にナビの帯（ジェスチャー）があれば入らない
        eq(534, r[3][3] - r[0][1], "X7: 穴の上の 4 つの丈");
        // 44dp で入らない時だけ小さい形＝下が 3px 短い X7 は 44dp 未満で入る
        int[][] rs = Screen.holeCol(new int[]{2582, 31, 2712, 1189 - 3}, hole, x7, 8);
        holeColOk(rs, new int[]{2582, 31, 2712, 1189 - 3}, hole, x7, "X7 下が 3px 短い・小さい形");
        ok(rs[0][2] - rs[0][0] < 114 && rs[0][2] - rs[0][0] >= 91, "X7 下が 3px 短い: 44dp 未満・35dp 以上");
        eq(113, rs[0][2] - rs[0][0], "X7 下が 3px 短い: 全部入る一番大きい形（113px・間 10dp）");
        eq(26, rs[1][1] - rs[0][3], "X7 下が 3px 短い: 間はまず 10dp のまま");
        // 下にナビ（48dp）: 下の区間 442px に 4 つ＝ボタンの大きさを先に取る（97px＝37dp・間 7dp＝18px でちょうど）
        int[][] rn = Screen.holeCol(new int[]{2582, 31, 2712, 1220 - 125}, hole, x7, 8);
        holeColOk(rn, new int[]{2582, 31, 2712, 1220 - 125}, hole, x7, "X7 下にナビ・小さい形");
        eq(97, rn[0][2] - rn[0][0], "X7 下にナビ: 37dp");
        eq(18, rn[1][1] - rn[0][3], "X7 下にナビ: 間 7dp");
        // 縦に入りきらない（12 個は小さい形でも）＝今の並び
        eq(null, Screen.holeCol(band, hole, x7, 12), "X7 12 個: 縦に入らない＝null");
        // スマホの数（帯の幅 87px＝47.3dp・1.8375px/dp・切り欠き y315–766）: 幅に 44dp＋縁 2dp×2 が入らない＝小さい形
        float zf = 1.8375f;
        int[] bandZ = {2159, 11, 2246, 1069};
        int[][] holeZ = {{2159, 315, 2246, 766}};
        int[][] rz = Screen.holeCol(bandZ, holeZ, zf, 8);
        holeColOk(rz, bandZ, holeZ, zf, "ZenFone 5・8 個");
        eq(8, rz.length, "ZenFone 5: 8 個");
        eq(64, rz[0][2] - rz[0][0], "ZenFone 5: 35dp（64px）＝36dp（66px）×4＋間 7dp×3 は上の区間 297px に入らない");
        eq(13, rz[1][1] - rz[0][3], "ZenFone 5: 間 7dp（13px）");
        ok(rz[3][3] <= 315 - 7 && rz[4][1] >= 766 + 7, "ZenFone 5: 切り欠きの上に 4 つ・下に 4 つ");
        eq(2159 + (87 - 64) / 2, rz[0][0], "ZenFone 5: 帯の幅の真ん中");
        // 帯が 35dp＋縁より狭い＝今の並び（60px＝32.7dp）
        eq(null, Screen.holeCol(new int[]{2186, 11, 2246, 1069}, holeZ, zf, 8), "帯が狭すぎる＝null");
        // 幅が足りても 44dp では縦に入らない（スマホの切り欠きの長さで帯の幅だけ 100px）＝小さい形
        int[] bandZw = {2146, 11, 2246, 1069};
        int[][] rzw = Screen.holeCol(bandZw, holeZ, zf, 7);
        holeColOk(rzw, bandZw, holeZ, zf, "切り欠きが長い・7 個・小さい形");
        ok(rzw[0][2] - rzw[0][0] < Math.round(44 * zf), "切り欠きが長い・7 個: 44dp 未満");
        holeColOk(Screen.holeCol(bandZw, holeZ, zf, 6), bandZw, holeZ, zf, "切り欠きが長い・6 個");
        ok(Screen.holeCol(bandZw, holeZ, zf, 6)[0][2] - Screen.holeCol(bandZw, holeZ, zf, 6)[0][0] >= Math.round(44 * zf), "6 個なら 44dp 以上（小さくしない）");
        // 穴が上寄り（上の区間には 1 つだけ）
        int[][] holeTop = {{2582, 180, 2712, 250}};
        int[][] rt = Screen.holeCol(band, holeTop, x7, 7);
        holeColOk(rt, band, holeTop, x7, "穴が上寄り");
        ok(rt[0][3] <= 180 && rt[1][1] >= 250, "穴が上寄り: 上に 1 つ・残りは穴の下");
        // 帯が広く数が少ない＝52dp・間 14dp のまま
        int[] wide = {0, 0, 200, 1200};
        int[][] rw = Screen.holeCol(wide, new int[0][], x7, 4);
        eq(135, rw[0][2] - rw[0][0], "広い帯: 52dp（135px）");
        eq(36, rw[1][1] - rw[0][3], "広い帯: 間 14dp（36px）");
        // 帯の横に外れた穴は避けない（帯に掛からない）
        holeColOk(Screen.holeCol(band, new int[][]{{100, 0, 200, 1200}}, x7, 8), band, new int[0][], x7, "帯の外の穴");
        // 帯の側
        eq(2, Screen.holeSide(new int[]{0, 0, 130, 0}), "右に穴");
        eq(0, Screen.holeSide(new int[]{130, 0, 0, 0}), "左に穴");
        eq(-1, Screen.holeSide(new int[]{0, 0, 0, 0}), "穴が無い");
        eq(-1, Screen.holeSide(new int[]{0, 130, 0, 0}), "上に穴（縦向き）＝今の並び");
        eq(-1, Screen.holeSide(new int[]{40, 0, 40, 0}), "両方（滝の縁）＝今の並び");
        eq(-1, Screen.holeSide(null), "insets が無い");
        eq(null, Screen.holeCol(null, hole, x7, 8), "帯が無い");
    }

    /** PCM の中身（サンプル i＝i×16 の int16 LE・i＝0..479）。改行（0x0a）・0x0d も入る。 */
    static byte[] pcmSpec() {
        byte[] d = new byte[960];
        for (int i = 0; i < 480; i++) {
            d[2 * i] = (byte) (i * 16);
            d[2 * i + 1] = (byte) ((i * 16) >> 8);
        }
        return d;
    }

    static void audioHead() {
        Audio.Head h = Audio.head("aframe 1 0 1700000000000 p48 1 960");
        ok(h != null && h.seq == 1 && h.pos == 0 && h.ms == 1700000000000L && "p48".equals(h.fmt) && h.rate == 48000 && !h.aac && h.k
                && h.total == 960, "PCM の頭");
        h = Audio.head("aframe 2 1024 1700000000000 a44 0 5,7");
        ok(h != null && h.aac && !h.k && h.rate == 44100 && Arrays.toString(h.lens).equals("[5, 7]") && h.total == 12, "AAC の頭（枠ごとの長さ）");
        ok(Audio.head("aframe 3 0 1 a48 0 1,1,1,1,1,1,1,1") != null, "AAC は 8 枠まで");
        ok(Audio.head("aframe 3 0 1 a48 0 2048") != null, "AAC の 1 枠は 2048 バイトまで");
        ok(Audio.head("aframe 3 0 1 p44 0 19200") != null, "PCM は 19200 バイトまで");
        ok(Audio.head("aframe 3 9007199254740991 1 p48 0 2") != null, "pos は 2^53 未満");
        String[] bad = {
                "aframe 0 0 1 p48 1 960",                   // 番号は 1 から
                "aframe 1 -1 1 p48 1 960",                  // 負の pos
                "aframe 1 9007199254740992 1 p48 1 960",    // 2^53
                "aframe 1 0 1 p48 1 961",                   // PCM は偶数
                "aframe 1 0 1 p48 1 0",
                "aframe 1 0 1 p48 1 19202",                 // PCM の上限の外
                "aframe 1 0 1 p48 1 480,480",               // PCM の長さは 1 つ
                "aframe 1 0 1 a48 1 1,1,1,1,1,1,1,1,1",     // 9 枠
                "aframe 1 0 1 a48 1 2049",                  // 1 枠の上限の外
                "aframe 1 0 1 a48 1 0",
                "aframe 1 0 1 a48 1 5,,7",
                "aframe 1 0 1 a48 1 5,7,",
                "aframe 1 0 1 p32 1 960",                   // 知らない形
                "aframe 1 0 1 p48 2 960",                   // k は 0 か 1
                "aframe 1 0 1 p48 1",                       // 足りない
                "aframe 1 0 1 p48 1 960 x",                 // 多い
                "aframe 1 0 1 p48 1 960 ",                  // 後ろの空白
                "aframe  1 0 1 p48 1 960",
                "aframe x 0 1 p48 1 960",
                "aframe 1 0 +1 p48 1 960",
                "aframe 1 0 1 p48 1 1e3",
                "aframe 99999999999999999 0 1 p48 1 960",   // 17 桁
                "vframe 1 0 1 p48 1 960",
                "",
        };
        for (String b : bad) eq(null, Audio.head(b), "断る頭: [" + b + "]");
        eq(null, Audio.head(null), "null");
        // 印: sign_reply(key, nonce, 頭 + " " + sha256(中身))（sha256 は行に書かない）
        byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 5);
        String nonce = "00112233445566778899aabbccddeeff";
        byte[] data = pcmSpec();
        String body = "aframe 1 0 1700000000000 p48 1 960";
        String mac = Proto.sign(key, "S\n" + nonce, body + " " + Audio.sha256hex(data));
        ok(Audio.signed(body, mac, data, key, nonce), "印が合う");
        byte[] d2 = data.clone();
        d2[5] ^= 1;
        ok(!Audio.signed(body, mac, d2, key, nonce), "中身を替えると合わない");
        ok(!Audio.signed("aframe 1 0 1700000000001 p48 1 960", mac, data, key, nonce), "頭を替えると合わない");
        ok(!Audio.signed(body, mac, data, key, "00112233445566778899aabbccddeef0"), "合言葉が違うと合わない");
        ok(!Audio.signed(body, mac.toUpperCase(), data, key, nonce), "印の形が違うと合わない");
        ok(!Audio.signed(body, Proto.sign(key, nonce, body + " " + Audio.sha256hex(data)), data, key, nonce), "S の付かない印は合わない");
        ok(!Audio.signed(body, Proto.sign(key, "S\n" + nonce, body), data, key, nonce), "中身の sha256 を含まない印は合わない");
        // Mac をスレッドごとに使い回す＝鍵が替わったら作り直す（前の鍵の Mac で確かめない）・同じ鍵の別の配列でも合う
        byte[] key2 = key.clone();
        key2[0] ^= 1;
        ok(!Audio.signed(body, mac, data, key2, nonce), "鍵が違うと合わない（使い回しの Mac は鍵で作り直す）");
        ok(Audio.signed(body, mac, data, key.clone(), nonce), "元の鍵（別の配列）に戻すと合う");
        for (int i = 0; i < 3; i++) ok(Audio.signed(body, mac, data, key, nonce), "続けて使い回しても合う " + i);
        short[] s = Audio.pcm16(data);
        ok(s.length == 480 && s[0] == 0 && s[1] == 16 && s[479] == 479 * 16, "s16le を読む");
        short[] neg = Audio.pcm16(new byte[]{(byte) 0xff, (byte) 0xff, 0x00, (byte) 0x80});
        ok(neg[0] == -1 && neg[1] == -32768, "負の数");
        // aend・astate
        eq("[3, 960]", Arrays.toString(Audio.end("aend 3 960")), "aend");
        eq(null, Audio.end("aend 0 960"), "aend の番号は 1 から");
        eq(null, Audio.end("aend 3"), "aend の形（足りない）");
        eq(null, Audio.end("aend 3 960 1"), "aend の形（多い）");
        eq(null, Audio.end("aend 3 -1"), "aend の pos");
        eq("[on, p48]", Arrays.toString(Audio.state("astate on p48")), "astate on");
        eq("[on, a44]", Arrays.toString(Audio.state("astate on a44")), "astate on AAC");
        eq("[off, null]", Arrays.toString(Audio.state("astate off")), "astate off");
        eq("[err, nodev]", Arrays.toString(Audio.state("astate err nodev")), "astate err nodev");
        eq("[err, fail]", Arrays.toString(Audio.state("astate err fail")), "astate err fail");
        eq("[err, build]", Arrays.toString(Audio.state("astate err build")), "astate err build");
        eq(null, Audio.state("astate err what"), "知らない訳は読み飛ばし");
        eq(null, Audio.state("astate on p32"), "知らない形は読み飛ばし");
        eq(null, Audio.state("astate off 1"), "off に値は無い");
        eq(null, Audio.state("astate on"), "on には形が要る");
        eq("PC に音の出口がありません", Audio.errNote("nodev"), "nodev の札");
        eq("PC の音を撮れません", Audio.errNote("fail"), "fail の札");
        eq("PC の音を撮れません", Audio.errNote("build"), "build の札");
    }

    static void audioForm() {
        eq("audio pcm 48000", Audio.form(Audio.ROUTE_USB, false, Audio.FORM_AUTO, 48000, false), "USB は生");
        eq("audio pcm 44100", Audio.form(Audio.ROUTE_USB, false, Audio.FORM_AUTO, 44100, false), "44.1k の電話は 44100 で頼む");
        eq("audio pcm 48000", Audio.form(Audio.ROUTE_USB, false, Audio.FORM_AUTO, 96000, true), "知らない率は 48000・USB は詰まりで替えない");
        eq("audio pcm 48000", Audio.form(Audio.ROUTE_NET, true, Audio.FORM_AUTO, 48000, false), "網の道で Wi-Fi（従量でない）は生");
        eq("audio aac 48000 128", Audio.form(Audio.ROUTE_NET, false, Audio.FORM_AUTO, 48000, false), "モバイル・従量の Wi-Fi は AAC 128");
        eq("audio aac 48000 96", Audio.form(Audio.ROUTE_NET, false, Audio.FORM_AUTO, 0, true), "詰まり中は 96");
        eq("audio aac 44100 128", Audio.form(Audio.ROUTE_USB, false, Audio.FORM_AAC, 44100, false), "いつも AAC（USB でも）");
        eq("audio aac 48000 96", Audio.form(Audio.ROUTE_NET, true, Audio.FORM_AAC, 48000, true), "いつも AAC の詰まり");
        eq(null, Audio.form(Audio.ROUTE_BT, true, Audio.FORM_AUTO, 48000, false), "Bluetooth は送らない");
        eq(null, Audio.form(Audio.ROUTE_NONE, true, Audio.FORM_AUTO, 48000, false), "道なし");
        eq(48000, Audio.rate(48000), "率 48000");
        eq(44100, Audio.rate(44100), "率 44100");
        eq(48000, Audio.rate(22050), "ほかは 48000");
        eq(768, Audio.kbpsOf("audio pcm 48000"), "生の速さ");
        eq(705, Audio.kbpsOf("audio pcm 44100"), "生の速さ（44.1k）");
        eq(96, Audio.kbpsOf("audio aac 48000 96"), "AAC の速さ");
        eq(0, Audio.kbpsOf(Audio.OFF), "切");
        // ASC（AAC-LC・率の番号・1ch＝csd-0）
        eq("1188", hex(Audio.asc(48000)), "48k の ASC");
        eq("1208", hex(Audio.asc(44100)), "44.1k の ASC");
        eq(null, Audio.asc(12345), "知らない率");
        // 言う行の覚え（言う中身が替わった時と接続が替わった時だけ）
        Audio.Say say = new Audio.Say();
        eq(null, say.next(0, 1, Audio.OFF), "新しい接続で切のまま＝何も言わない");
        eq("audio pcm 48000", say.next(0, 1, "audio pcm 48000"), "入＝言う");
        say.sent("audio pcm 48000");
        eq(null, say.next(0, 1, "audio pcm 48000"), "同じ中身は言わない");
        eq("audio aac 48000 128", say.next(0, 1, "audio aac 48000 128"), "形が替わった（網・詰まり）");
        eq("audio aac 48000 128", say.next(0, 1, "audio aac 48000 128"), "送れなかった（sent を呼ばない）＝次も言う");
        say.sent("audio aac 48000 128");
        eq("audio aac 48000 128", say.next(0, 2, "audio aac 48000 128"), "接続が替わったら言い直す");
        say.sent("audio aac 48000 128");
        eq("audio aac 48000 128", say.next(1, 2, "audio aac 48000 128"), "道が替わったら言い直す");
        say.sent("audio aac 48000 128");
        eq(Audio.OFF, say.next(1, 2, Audio.OFF), "入→切は audio off");
        say.sent(Audio.OFF);
        eq(null, say.next(1, 2, Audio.OFF), "audio off は 1 回");
        eq(null, say.next(1, 3, null), "言う物が無い（Bluetooth）");
        eq(Audio.OFF, say.said(), "言った物");
    }

    /** 返事のパネルの頭の行（行の幅＝画面−パネルの外の余白 16−内の余白 24）。縦のスマホでも名前が読め、× が行の内。 */
    static void replyHead() {
        for (int screen : new int[]{360, 393, 411, 443}) {
            int row = screen - 40;
            int[] h = Layout.replyHead(row);
            ok(h[1] >= Layout.RH_NAME_MIN, "縦 " + screen + "dp: 名前が " + Layout.RH_NAME_MIN + "dp 以上（" + h[1] + "）");
            ok(h[2] <= row, "縦 " + screen + "dp: × の右端が行の内（" + h[2] + "/" + row + "）");
            eq(2, h[0], "縦 " + screen + "dp は 2 段");
            ok(Layout.RH_NAV * 2 + Layout.RH_COUNT + Layout.RH_AGO <= row, "縦 " + screen + "dp: 下の段（‹ 数 › 何分前）も行の内");
        }
        for (int screen : new int[]{732, 800, 915}) {
            int row = screen - 40;
            int[] h = Layout.replyHead(row);
            eq(1, h[0], "横 " + screen + "dp は 1 段");
            ok(h[1] >= Layout.RH_NAME_MIN && h[2] <= row, "横 " + screen + "dp: 名前が読め × が行の内");
        }
        int[] z = Layout.replyHead(0);
        ok(z[1] >= 0, "幅 0 でも名前の幅は負にしない");
    }

    /** 詰まりの印は PC を替えた・Wi-Fi が来た時に忘れる（最長 5 分 AAC のままにしない）。 */
    static void chokeReset() {
        Audio.Choke p = new Audio.Choke(Audio.Choke.PCM_BACK_MS);
        p.event(0);
        p.event(1000);
        p.event(2000);
        ok(p.low(2000), "詰まって AAC");
        p.reset();
        ok(!p.low(3000), "忘れたら生の音へ");
        p.event(4000);
        p.event(5000);
        ok(!p.low(5000), "忘れた後は 3 回を数え直す（前の 3 回を数えない）");
        p.event(6000);
        ok(p.low(6000), "数え直して 3 回で AAC");
    }

    static void audioChoke() {
        // サーバーが流れを作り直した（pos を数え直した）＝鳴り始めの行の pos が受けた最後の行の終わりより前
        ok(Audio.restarted(true, 0, 1440000), "作り直した流れの鳴り始め（pos 0・前の終わり 1440000）");
        ok(!Audio.restarted(false, 0, 1440000), "鳴り始めでない行は作り直しと見ない（同じ鳴りの重なり＝捨てる）");
        ok(!Audio.restarted(true, 1500000, 1440000), "無音の後の次の鳴り（pos は進む）は作り直しではない");
        ok(!Audio.restarted(true, 1440000, 1440000), "前の終わりちょうど（続き）も作り直しではない");
        ok(!Audio.restarted(true, 0, -1), "まだ何も受けていない");
        Audio.Choke c = new Audio.Choke();
        ok(!c.low(0), "始めは 128");
        c.event(1000);
        c.event(5000);
        ok(!c.low(6000), "2 回では替えない");
        c.event(21000);
        ok(c.low(21000), "20 秒に 3 回で 96");
        ok(c.low(80999), "96 で 60 秒たつまでは 96");
        ok(!c.low(81000), "60 秒何も無ければ 128 へ");
        c.event(100000);
        c.event(110000);
        c.event(120001);
        ok(!c.low(120001), "3 回が 20 秒を越えて散れば替えない");
        c.event(125000);
        ok(c.low(125000), "直近の 3 回が 20 秒の内");
        c.event(150000);
        ok(c.low(209999), "96 の間に来た詰まりで延びる");
        ok(!c.low(210000), "最後の詰まりから 60 秒で 128");
        // 網の道の生の音が詰まった→AAC は 5 分何も無ければ戻す（行ったり来たりしない）
        Audio.Choke p = new Audio.Choke(Audio.Choke.PCM_BACK_MS);
        p.event(0);
        p.event(1000);
        p.event(2000);
        ok(p.low(2000), "20 秒に 3 回で AAC へ");
        ok(p.low(301999), "5 分たつまでは AAC");
        ok(!p.low(302000), "5 分何も無ければ生の音へ");
        // 形の決め: 網の道の生の音が詰まった時は Wi-Fi でも AAC 128（呼ぶ側が near を偽にする）
        eq("audio aac 48000 128", Audio.form(Audio.ROUTE_NET, false, Audio.FORM_AUTO, 48000, false), "網の道で詰まった生の音は AAC 128");
        eq("audio pcm 48000", Audio.form(Audio.ROUTE_USB, false, Audio.FORM_AUTO, 48000, false), "USB は生の音のまま");
    }

    static short[] tone(int n, int v) {
        short[] s = new short[n];
        Arrays.fill(s, (short) v);
        return s;
    }

    static void audioJit() {
        short[] out = new short[48000];
        eq(30, Audio.baseMs(false, true), "USB の PCM の目安は 30ms");
        eq(50, Audio.baseMs(false, false), "Wi-Fi の PCM の目安は 50ms");
        eq(100, Audio.baseMs(true, true), "AAC の目安は 100ms（1.30 の実機で 150 から）");
        // 鳴り始めは目安まで溜めてから（USB 30ms＝1440 サンプル）
        Audio.Jit j = new Audio.Jit(48000, 30);
        j.put(0, true, 1000, tone(480, 100), 0, 480, 0);
        eq(0, j.take(out, 240, 0), "鳴り始めは目安まで溜める");
        ok(j.priming() && !j.playing() && j.busy(), "溜め中");
        j.put(480, false, 0, tone(480, 100), 0, 480, 10);
        eq(0, j.take(out, 240, 10), "まだ 20ms");
        j.put(960, false, 0, tone(480, 100), 0, 480, 20);
        ok(j.playing(), "30ms 溜まった＝鳴らす");
        eq(240, j.take(out, 240, 20), "5ms 分ずつ出す");
        eq(0, j.onsetAt(), "鳴り始めのサンプル（振れ 100 ≥ 1/4096）は最初");
        eq(1000L, j.onsetMs(), "その鳴りの k=1 の ms");
        eq(1200, j.buffered(), "残り 25ms");
        eq(25, j.bufferedMs(), "溜めの ms");
        eq(1200, j.take(out, 4800, 30), "残りを全部");
        eq(-1, j.onsetAt(), "鳴り始めは 1 回だけ");
        // 空になっただけでは空振りにしない（出口に残りがある間に次が来れば途切れない）。出口が途切れた＝空振り＝目安＋20ms・溜め直す
        eq(0, j.take(out, 240, 40), "空");
        eq(0L, j.unders, "空だけでは空振りにしない");
        ok(j.dry() && j.playing(), "鳴らし中で空");
        j.underrun(40);   // 出口（AudioTrack）が途切れた
        eq(1L, j.unders, "空振り 1 回");
        eq(50, j.targetMs(), "目安＋20ms");
        ok(j.priming(), "溜め直す");
        j.put(1440, false, 0, tone(1440, 100), 0, 1440, 50);
        eq(0, j.take(out, 240, 50), "目安（50ms）まで溜め直す");
        eq(1L, j.unders, "溜め直しの間は空振りに数えない");
        j.put(2880, false, 0, tone(960, 100), 0, 960, 60);
        ok(j.playing(), "50ms で鳴らす");
        // 空振りの無い 10 秒ごとに −5ms（下限は始めの値）
        j.take(out, 240, 10039);
        eq(50, j.targetMs(), "10 秒たつまでは同じ");
        j.take(out, 240, 10040);
        eq(45, j.targetMs(), "空振りから 10 秒で −5ms");
        j.take(out, 240, 15000);
        eq(45, j.targetMs(), "次の 10 秒まではそのまま");
        j.take(out, 240, 20040);
        eq(40, j.targetMs(), "20 秒で −10ms");
        // aend: そこまで鳴らし終えたら空振りに数えない
        j.end(3840);
        eq(1440, j.take(out, 4800, 20050), "残りを出す");
        eq(0, j.take(out, 240, 20060), "鳴り終わり");
        eq(1L, j.unders, "aend まで鳴らし終えたら空振りに数えない");
        ok(!j.busy(), "鳴っていない");
        for (int i = 0; i < 4; i++) j.take(out, 240, 30060 + i * 10000);
        eq(30, j.targetMs(), "下限は始めの値");
        // 目安の上限は 400ms
        Audio.Jit cap = new Audio.Jit(48000, 390);
        cap.put(0, true, 0, tone(18720, 1), 0, 18720, 0);
        eq(18720, cap.take(out, 48000, 0), "390ms");
        eq(0, cap.take(out, 240, 1), "空");
        cap.underrun(1);
        eq(400, cap.targetMs(), "上限 400ms");
        cap.underrun(2);
        eq(400, cap.targetMs(), "溜め直し中（鳴らしていない）の途切れは数えない・上限のまま");
        eq(1L, cap.unders, "溜め直し中は数えない");
        // 道が替わった＝目安の始めも替える
        Audio.Jit sb = new Audio.Jit(48000, 30);
        sb.setBase(50);
        eq(50, sb.targetMs(), "目安も替わる");
        eq(50, sb.baseMs(), "始めの値");

        // 同じ鳴りの中の pos の飛び（捨てた行）＝無音で埋める（60ms まで）
        Audio.Jit g = new Audio.Jit(48000, 30);
        g.put(0, true, 5, tone(1440, 50), 0, 1440, 0);
        g.put(1920, false, 0, tone(480, 70), 0, 480, 10);   // 480 サンプル（10ms）飛んだ
        eq(1L, g.gaps, "飛び 1 回");
        eq(480L, g.fills, "飛んだ分を無音で埋める");
        eq(2400, g.take(out, 4800, 10), "埋めた分も出す");
        ok(out[1439] == 50 && out[1440] == 0 && out[1919] == 0 && out[1920] == 70, "埋めた所は無音");
        g.put(2400 + 2881, false, 0, tone(480, 70), 0, 480, 20);   // 60ms を越える飛び
        ok(g.priming(), "60ms を越える飛び＝鳴り始めとして溜め直す");
        eq(480L, g.fills, "越えた分は埋めない");
        eq(0, g.take(out, 240, 20), "溜め直し中は鳴らさない");
        eq(0L, g.unders, "溜め直しは空振りに数えない");
        g.put(2400 + 2881 + 240, false, 0, tone(480, 70), 0, 480, 21);   // 240 重なる
        eq(720, g.buffered(), "重なった所は捨てる");
        g.put(100, false, 0, tone(480, 70), 0, 480, 22);
        eq(720, g.buffered(), "古い行は捨てる");
        // ちょうど 60ms の飛びは埋める
        Audio.Jit g60 = new Audio.Jit(48000, 30);
        g60.put(0, true, 0, tone(1440, 1), 0, 1440, 0);
        g60.put(1440 + 2880, false, 0, tone(480, 1), 0, 480, 0);
        eq(2880L, g60.fills, "60ms は埋める");
        ok(g60.playing(), "鳴らしたまま");

        // 目安＋200ms を越えたら目安まで一度に捨てる
        Audio.Jit d = new Audio.Jit(48000, 30);
        d.put(0, true, 0, tone(9600, 9), 0, 9600, 0);
        eq(9600, d.buffered(), "目安＋200ms までは捨てない");
        d.put(9600, false, 0, tone(9600, 9), 0, 9600, 0);
        eq(1440, d.buffered(), "目安＋200ms を越えたら目安まで一度に捨てる");
        eq(19200L - 1440, d.drops, "捨てた数");
        ok(d.playing(), "鳴らしたまま");

        // 目安＋40ms を 1 秒越え続けたら 100 サンプルに 1 つ間引く（目安まで縮んだら止める）
        Audio.Jit t = new Audio.Jit(48000, 30);
        t.put(0, true, 0, tone(4800, 9), 0, 4800, 0);
        short[] o = new short[100];
        eq(100, t.take(o, 100, 0), "越え始め");
        eq(100, t.take(o, 100, 999), "1 秒たつまでは間引かない");
        eq(0L, t.thins, "まだ");
        int before = t.buffered();
        eq(100, t.take(o, 100, 1000), "1 秒越え続けた＝間引く");
        eq(101, before - t.buffered(), "100 サンプルに 1 つ");
        eq(1L, t.thins, "間引いた数");
        t.take(out, 3100, 1001);
        ok(t.buffered() <= 1440, "目安まで縮んだ: " + t.buffered());
        before = t.buffered();
        eq(100, t.take(o, 100, 1002), "縮んだら間引かない");
        eq(100, before - t.buffered(), "1 つも捨てない");

        // 鳴り始めのサンプル＝最初の振れ ≥ 1/4096（|x| ≥ 8）・その位置と k=1 からの ms
        Audio.Jit on = new Audio.Jit(48000, 30);
        short[] q = new short[1440];
        q[100] = 7;     // 1/4096 より小さい
        q[200] = -8;    // ここ
        q[300] = 900;
        on.put(4800, true, 1700000000123L, q, 0, 1440, 0);
        short[] o3 = new short[150];
        eq(150, on.take(o3, 150, 0), "1 回目");
        eq(-1, on.onsetAt(), "まだ鳴り始めまで来ていない");
        eq(150, on.take(o3, 150, 0), "2 回目");
        eq(50, on.onsetAt(), "最初の振れ ≥ 1/4096 の位置");
        eq(1700000000123L, on.onsetMs(), "その鳴りの k=1 の ms");
        eq(4, on.onsetOffMs(), "k=1 の最初から 200 サンプル＝4ms");
        eq(150, on.take(o3, 150, 0), "3 回目");
        eq(-1, on.onsetAt(), "1 回だけ");

        // 目安より短い鳴り（aend が先に届いた）＝目安を待たずに鳴らす・鳴り終わりの後に遅れて来た続き（AAC の戻し手の最後の枠）も鳴らし切る
        Audio.Jit sh = new Audio.Jit(48000, 150);
        sh.put(0, true, 0, tone(1024, 20), 0, 1024, 0);
        ok(sh.priming(), "AAC の目安 150ms まで溜める");
        sh.end(1024);
        ok(sh.playing(), "鳴り終わりまで届いた＝目安を待たずに鳴らす");
        eq(1024, sh.take(out, 4800, 0), "全部");
        eq(0, sh.take(out, 240, 1), "鳴り終わり");
        sh.put(1024, false, 0, tone(1024, 20), 0, 1024, 2);
        ok(sh.playing(), "遅れて来た続きも鳴らす");
        eq(1024, sh.take(out, 4800, 2), "続き");
        eq(0, sh.take(out, 240, 3), "鳴り終わり");
        eq(0L, sh.unders, "どちらも空振りではない");
        sh.put(48000, true, 9, tone(1024, 20), 0, 1024, 4);
        ok(sh.priming(), "次の鳴り始めは溜めてから");
        // aend が鳴り始めの前に来ても（鳴っていない）何もしない
        Audio.Jit e0 = new Audio.Jit(48000, 30);
        e0.end(100);
        ok(!e0.busy(), "鳴っていない時の aend は読み流す");
        // 鳴りの中身より先に着いた aend も覚える（AAC は戻した音が後から溜めへ入る）・戻し手が抱えた最後の 1 枠は待たない
        Audio.Jit ea = new Audio.Jit(48000, 150);
        ea.endSlack(1024);
        ea.put(0, true, 0, tone(1024, 20), 0, 1024, 0);
        ea.end(1024);
        eq(1024, ea.take(out, 4800, 0), "前の鳴り");
        eq(0, ea.take(out, 240, 1), "前の鳴りの終わり");
        ok(!ea.busy(), "鳴っていない");
        ea.end(1024);
        ok(!ea.busy(), "鳴らし終えた鳴りの aend は読み流す");
        ea.end(48000 + 3072);   // 次の鳴りの aend が中身より先に着いた
        ok(!ea.busy(), "まだ鳴っていない");
        ea.put(48000, true, 7, tone(2048, 20), 0, 2048, 10);   // 3 枠のうち 2 枠を戻した（戻し手が最後の 1 枠を抱える）
        ok(ea.playing(), "先に着いた aend を覚えている＝目安を待たずに鳴らす");
        eq(2048, ea.take(out, 4800, 10), "戻した分");
        eq(0, ea.take(out, 240, 11), "鳴り終わり");
        ok(!ea.busy() && !ea.dry(), "抱えた 1 枠は待たない＝空振りにしない");
        // aend に届く前に空になった（戻し手が遅れた）＝鳴り終わりにせず鳴らし中のまま待つ
        Audio.Jit el = new Audio.Jit(48000, 30);
        el.put(0, true, 0, tone(1440, 20), 0, 1440, 0);
        el.end(4800);
        eq(1440, el.take(out, 4800, 0), "届いた分");
        eq(0, el.take(out, 240, 1), "空");
        ok(el.dry() && el.playing(), "aend まで届いていない＝鳴らし中のまま");
        el.put(1440, false, 0, tone(3360, 20), 0, 3360, 2);
        eq(3360, el.take(out, 4800, 2), "続きを間を空けずに鳴らす");
        eq(0, el.take(out, 240, 3), "鳴り終わり");
        ok(!el.busy(), "aend まで鳴らした");
        // 鳴りの途中で行が途絶えた＝諦めて鳴っていない様子へ（次の行は鳴り始めとして溜める）
        Audio.Jit ab = new Audio.Jit(48000, 30);
        ab.put(0, true, 0, tone(1440, 9), 0, 1440, 0);
        eq(1440, ab.take(out, 4800, 0), "鳴らす");
        eq(0, ab.take(out, 240, 1), "空");
        ok(ab.dry() && ab.busy(), "鳴らし中で空");
        ab.abandon();
        ok(!ab.busy() && !ab.dry(), "諦めた＝鳴っていない");
        ab.put(5000, false, 0, tone(480, 9), 0, 480, 2000);
        ok(ab.priming(), "次の行は鳴り始めとして溜める");
        // 出口が途切れても溜めに目安以上あれば溜め直さず鳴らし続ける（目安だけ上げる）
        Audio.Jit uk = new Audio.Jit(48000, 30);
        uk.put(0, true, 0, tone(4800, 9), 0, 4800, 0);
        eq(240, uk.take(out, 240, 0), "鳴らす");
        uk.underrun(1);
        ok(uk.playing(), "溜めに 50ms 以上ある＝鳴らし続ける");
        eq(50, uk.targetMs(), "目安は上げる");
    }

    /** 偽のサーバー（Pipe）につないだ Link。cur[0] に PC から書く・fromPhone にスマホが書いた行。 */
    static Link pipeLink(final byte[] key, final Pipe[] cur, final java.util.concurrent.LinkedBlockingQueue<String> fromPhone, Link.Listener l) {
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("t", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "f7";
            }

            public byte[] key() {
                return key;
            }
        }, l);
        link.retryMs = 10000;   // 切れた後につなぎ直さない（試験の間）
        return link;
    }

    static byte[] signedLine(byte[] key, String nonce, String body) {
        return (body + " " + Proto.sign(key, "S\n" + nonce, body) + "\n").getBytes(StandardCharsets.UTF_8);
    }

    /** aframe の行と中身（印は sha256 を含む）。 */
    static byte[] aframeBytes(byte[] key, String nonce, String body, byte[] data) {
        byte[] head = (body + " " + Proto.sign(key, "S\n" + nonce, body + " " + Audio.sha256hex(data)) + "\n").getBytes(StandardCharsets.UTF_8);
        byte[] all = Arrays.copyOf(head, head.length + data.length);
        System.arraycopy(data, 0, all, head.length, data.length);
        return all;
    }

    static void upPipe(Link link, Pipe[] cur, java.util.concurrent.LinkedBlockingQueue<String> fromPhone, byte[] key, String nonce, String caps)
            throws Exception {
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "つなぐと hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "印付きの ping");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(signedLine(key, nonce, "ok 1"));
        if (caps != null) w.write(signedLine(key, nonce, caps));
        cur[0].feed(w.toByteArray());
        waitFor(link, Link.State.UP, "つながった");
        for (int i = 0; i < 100 && caps != null && !link.capsSeen(); i++) Thread.sleep(20);
    }

    /**
     * 届かない住所（断られる口）の後、並びにまだ試していない住所があれば retryMs 寝ずに次へ。
     * 一巡したら今まで通り寝る（詰めて回らない）。Addrs.hasNext の形。caps の seen。
     */
    static void v134() throws Exception {
        Addrs.Cand a = new Addrs.Cand(Addrs.LAN, "10.0.41.19"), b = new Addrs.Cand(Addrs.LAN, "10.0.41.6"),
                t = new Addrs.Cand(Addrs.TS, "100.64.0.14");
        List<Addrs.Cand> l = java.util.Arrays.asList(a, b, t);
        ok(Addrs.hasNext(l, a) && Addrs.hasNext(l, b), "後ろに候補がある");
        ok(!Addrs.hasNext(l, t), "最後＝一巡した");
        ok(!Addrs.hasNext(java.util.Arrays.asList(a), a), "1 つだけ＝寝る");
        ok(Addrs.hasNext(l, new Addrs.Cand(Addrs.LAN, "10.0.41.99")), "候補が替わった＝頭から（まだ試していない）");
        ok(!Addrs.hasNext(l, null) && !Addrs.hasNext(new ArrayList<Addrs.Cand>(), a), "無い");
        // 前に使った fit から始める（刻みに乗った FIT_MIN〜4096 だけ）
        eq(960, Screen.seedFit(960), "前の fit");
        eq(0, Screen.seedFit(0), "無い＝今まで通り");
        eq(0, Screen.seedFit(961), "刻みに乗らない＝壊れた値");
        eq(0, Screen.seedFit(576), "FIT_MIN より小さい");
        eq(0, Screen.seedFit(4160), "4096 より大きい");
        eq(960, Screen.nextFit(Screen.seedFit(960), 0, 0), "絵を見るまでは前の値のまま");
        eq(960, Screen.nextFit(960, 919 / 64 * 64 + 64, 5000), "同じくらい＝替えない（作り直さない）");
        eq(1600, Screen.nextFit(960, 1600, Screen.FIT_UP_MS), "向きが替わって大きく要る＝0.4 秒で上げる");
        // 断られる口 3 つを順に試す: 1→2・2→3 は寝ない、3→1（一巡）は retryMs 寝る
        java.net.ServerSocket dead = new java.net.ServerSocket(0, 1, java.net.InetAddress.getByName("127.0.0.1"));
        final int port = dead.getLocalPort();
        dead.close();
        final List<Long> at = java.util.Collections.synchronizedList(new ArrayList<Long>());
        final int[] idx = {-1};
        final byte[] key = new byte[32];
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                return new java.net.Socket();
            }

            public java.net.SocketAddress where() {
                at.add(System.nanoTime() / 1000000L);
                idx[0] = (idx[0] + 1) % 3;
                return new java.net.InetSocketAddress("127.0.0.1", port);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }

            public boolean another() {
                return idx[0] < 2;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        link.retryMs = 1000;
        link.start();
        for (int i = 0; i < 300 && at.size() < 5; i++) Thread.sleep(10);
        link.stop();
        ok(at.size() >= 4, "4 回は試した（" + at + "）");
        long g1 = at.get(1) - at.get(0), g2 = at.get(2) - at.get(1), g3 = at.get(3) - at.get(2);
        System.out.println("  1.34 届かない住所の後の間: 1→2 " + g1 + " ms・2→3 " + g2 + " ms・一巡 " + g3 + " ms（前は毎回 1000 ms）");
        ok(g1 < 500 && g2 < 500, "まだ試していない住所へはすぐ（" + g1 + "・" + g2 + " ms）");
        ok(g3 >= 900, "一巡したら寝る（" + g3 + " ms）");
        // caps の seen: 聞くまで偽・caps に seen で真
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final byte[] k2 = new byte[32];
        for (int i = 0; i < 32; i++) k2[i] = (byte) (i * 5 + 2);
        Link pl = pipeLink(k2, cur, fromPhone, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        upPipe(pl, cur, fromPhone, k2, "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf", "caps reply seen");
        ok(pl.seenOk() && pl.replyOk(), "caps に seen");
        pl.stop();
        Link p2 = pipeLink(k2, cur, fromPhone, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        fromPhone.clear();
        upPipe(p2, cur, fromPhone, k2, "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf", "caps reply sayback");
        ok(!p2.seenOk(), "古い受け口（seen なし）＝電話の中だけで隠す");
        p2.stop();
    }

    /** mons の並び・ボタンの次と字・view の full:N・Link の mons の行。 */
    static void v173() throws Exception {
        Screen.Mons m = Screen.Mons.parse("2,1*,3");
        ok(m != null && m.many(), "3 枚");
        eq("[2, 1, 3]", Arrays.toString(m.nums), "左からの並び");
        eq(1, m.prim, "主の画面の位置");
        eq("2/3", m.label(0), "選んでいない＝主の画面（左から 2 枚目）");
        eq(3, m.next(0), "主の次＝右の画面");
        eq(2, m.next(3), "最後の次は最初（左の画面）");
        eq(1, m.next(2), "左の次は主");
        eq("1/3", m.label(2), "左の画面");
        eq("2/3", m.label(7), "無い番号（抜いた）＝主の画面（受け口と同じ戻し方）");
        ok(Screen.Mons.parse("-") == Screen.NO_MONS && !Screen.NO_MONS.many(), "1 枚＝釦なし");
        for (String bad : new String[]{"", "1", "1*", "0,1", "1,1", "1*,2*", "1,,2", "1,x", "100,1", "1,2 ", "a"})
            ok(Screen.Mons.parse(bad) == null, "形が違う＝読み飛ばす: [" + bad + "]");
        Screen.Mons two = Screen.Mons.parse("1,2");
        eq(0, two.prim, "* が無い＝頭を主の扱い");
        // view の範囲: 画面全体・並びにある番号の時だけ full:N
        eq("full:3", Screen.monMode("full", m, 3), "画面全体で右の画面");
        eq("full", Screen.monMode("full", m, 0), "選んでいない＝今まで通り（主の画面）");
        eq("full", Screen.monMode("full", m, 7), "抜いた画面＝今まで通り（番号は覚えたまま）");
        eq("app", Screen.monMode("app", m, 3), "Claude の窓は替えない");
        eq("full", Screen.monMode("full", Screen.NO_MONS, 3), "1 枚の PC");
        eq("full", Screen.monMode("full", null, 3), "並びを知らない");
        ok(Screen.view(5, "full:3", 2, "v").startsWith("view 5 full:3 80 "), "view の行に full:N（" + Screen.view(5, "full:3", 2, "v") + "）");
        ok(Screen.view(5, "full", 2, "v").startsWith("view 5 full 80 "), "1 枚の時は今まで通り");
        ok(Screen.view(5, "full:x", 2, null).startsWith("view 5 app "), "形の違う範囲は今まで通り app へ丸める");
        // Link: caps mons のサーバーだけ monsOk・mons の行を受け手へ（署名付き・形が違えば読み飛ばし・切らない）
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i * 7 + 3);
        final String nonce = "b0b1b2b3b4b5b6b7b8b9babbbcbdbebf";
        final java.util.concurrent.LinkedBlockingQueue<String> got = new java.util.concurrent.LinkedBlockingQueue<>();
        Link.Listener l = new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void mons(Screen.Mons mm) {
                got.add(Arrays.toString(mm.nums) + "@" + mm.prim);
            }
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link = pipeLink(key, cur, fromPhone, l);
        upPipe(link, cur, fromPhone, key, nonce, "caps wheelf mod screen mons");
        ok(link.monsOk(), "caps に mons");
        ok(!link.mons().many(), "聞くまで 1 枚");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(signedLine(key, nonce, "mons 2,1*"));
        w.write(signedLine(key, nonce, "mons 1,1"));   // 形が違う＝読み飛ばし
        w.write(signedLine(key, nonce, "mons -"));
        cur[0].feed(w.toByteArray());
        java.util.concurrent.TimeUnit sec = java.util.concurrent.TimeUnit.SECONDS;
        eq("[2, 1]@1", got.poll(3, sec), "並びを受け手へ");
        eq("[]@0", got.poll(3, sec), "1 枚に減った");
        eq(Link.State.UP, link.state(), "形の違う mons では切らない");
        ok(!link.mons().many(), "今の並び＝1 枚");
        cur[0].feed(signedLine(key, nonce, "mons 3,1*"));
        eq("[3, 1]@1", got.poll(3, sec), "増えた");
        ok(link.mons().many() && link.mons().indexOf(3) == 0, "今の並び");
        byte[] bad = signedLine(key, nonce, "mons 2,1*");
        bad[bad.length - 3] ^= 1;   // 印を壊す
        cur[0].feed(bad);
        waitFor(link, Link.State.BADKEY, "印の合わない mons＝切る");
        link.stop();
        Link old = pipeLink(key, cur, fromPhone, l);
        fromPhone.clear();
        upPipe(old, cur, fromPhone, key, nonce, "caps wheelf mod screen");
        cur[0].feed(signedLine(key, nonce, "mons 2,1*"));
        Thread.sleep(200);
        ok(!old.monsOk() && !old.mons().many(), "caps に mons の無い受け口＝full:N を言わない・並びは 1 枚のまま");
        old.stop();
    }

    /** Link が aframe（二進）・aend・astate を読む（偽のサーバー＝Pipe）。 */
    static void linkAudio() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i * 5 + 2);
        final String nonce = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
        final java.util.concurrent.LinkedBlockingQueue<String> got = new java.util.concurrent.LinkedBlockingQueue<>();
        final java.util.concurrent.LinkedBlockingQueue<Audio.Frame> frames = new java.util.concurrent.LinkedBlockingQueue<>();
        Link.Listener l = new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void aframe(Audio.Frame f) {
                frames.add(f);
                got.add("aframe " + f.seq);
            }

            public void aend(long seq, long pos) {
                got.add("aend " + seq + " " + pos);
            }

            public void astate(String word, String value) {
                got.add("astate " + word + (value != null ? " " + value : ""));
            }
        };
        java.util.concurrent.TimeUnit sec = java.util.concurrent.TimeUnit.SECONDS;
        // caps の前は「聞いていない」・caps audio で audioOk
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link = pipeLink(key, cur, fromPhone, l);
        upPipe(link, cur, fromPhone, key, nonce, null);
        ok(!link.capsSeen() && !link.audioOk(), "caps を聞くまで決めない");
        cur[0].feed(signedLine(key, nonce, "caps wheelf mod audio"));
        for (int i = 0; i < 100 && !link.capsSeen(); i++) Thread.sleep(20);
        ok(link.capsSeen() && link.audioOk(), "caps に audio");
        // 中身に改行・0x0d を含む PCM の行・AAC の行（2 枠）・aend・astate（順のまま）
        byte[] pcm = pcmSpec();
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(signedLine(key, nonce, "astate on p48"));
        w.write(aframeBytes(key, nonce, "aframe 1 0 1700000000000 p48 1 960", pcm));
        w.write(aframeBytes(key, nonce, "aframe 2 480 1700000000010 p48 0 960", pcm));
        w.write(signedLine(key, nonce, "aend 3 960"));
        byte[] aac = {1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2};
        w.write(aframeBytes(key, nonce, "aframe 4 0 1700000000000 a48 1 5,7", aac));
        w.write(signedLine(key, nonce, "astate err nodev"));
        w.write(signedLine(key, nonce, "astate err what"));   // 形が違う＝読み飛ばし（切らない）
        w.write(signedLine(key, nonce, "aend 5"));            // 同じ
        w.write(signedLine(key, nonce, "astate off"));
        cur[0].feed(w.toByteArray());
        List<String> seen = new ArrayList<>();
        for (int i = 0; i < 7; i++) {
            String s = got.poll(3, sec);
            if (s == null) break;
            seen.add(s);
        }
        eq("[astate on p48, aframe 1, aframe 2, aend 3 960, aframe 4, astate err nodev, astate off]", seen.toString(), "順のまま受け手へ");
        Audio.Frame f1 = frames.poll(), f2 = frames.poll(), f4 = frames.poll();
        ok(f1 != null && f1.pos == 0 && f1.k && f1.ms == 1700000000000L && "p48".equals(f1.fmt) && Arrays.equals(pcm, f1.data), "PCM の中身（改行を含む二進）");
        ok(f1.at > 0, "受けた時刻");
        ok(f2 != null && f2.pos == 480 && !f2.k && Arrays.equals(pcm, f2.data), "続きの行");
        ok(f4 != null && f4.aac && Arrays.toString(f4.lens).equals("[5, 7]") && Arrays.equals(aac, f4.data), "AAC の行（枠ごとの長さ）");
        eq(Link.State.UP, link.state(), "形の違う aend・astate では切らない");
        ok(link.send("ping"), "その後も送れる");
        // 中身を替えた（sha256 が印と合わない）＝偽のサーバー＝BADKEY で切る
        byte[] bad = aframeBytes(key, nonce, "aframe 6 960 1700000000020 p48 0 960", pcm);
        bad[bad.length - 1] ^= 1;
        cur[0].feed(bad);
        waitFor(link, Link.State.BADKEY, "中身の sha256 が印と合わない aframe＝切る");
        ok(frames.isEmpty(), "受け手へ渡さない");
        link.stop();

        // 形の違う頭（PCM の奇数の長さ）＝流れを失う＝印を確かめる前に切る（BADKEY ではない・中身は読まない）
        Pipe[] cur2 = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fp2 = new java.util.concurrent.LinkedBlockingQueue<>();
        final Link.State[] last = {null};
        Link link2 = pipeLink(key, cur2, fp2, new Link.Listener() {
            public void state(Link.State s) {
                last[0] = s;
            }

            public void released() {
            }

            public void aframe(Audio.Frame f) {
                frames.add(f);
            }
        });
        upPipe(link2, cur2, fp2, key, nonce, "caps audio");
        String hb = "aframe 1 0 1 p48 1 961";
        cur2[0].feed((hb + " " + Proto.sign(key, "S\n" + nonce, hb) + "\n").getBytes(StandardCharsets.UTF_8));
        waitFor(link2, Link.State.DOWN, "形の違う aframe の頭＝切る");
        ok(frames.isEmpty(), "受け手へ渡さない");
        link2.stop();

        // 印の違う aend・astate＝偽のサーバー＝BADKEY
        Pipe[] cur3 = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fp3 = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link3 = pipeLink(key, cur3, fp3, l);
        upPipe(link3, cur3, fp3, key, nonce, "caps audio");
        cur3[0].feed(("astate err nodev " + "0".repeat(64) + "\n").getBytes(StandardCharsets.UTF_8));
        waitFor(link3, Link.State.BADKEY, "印の違う astate＝切る");
        link3.stop();
        got.clear();
        // caps に audio が無いサーバー
        Pipe[] cur4 = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fp4 = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link4 = pipeLink(key, cur4, fp4, l);
        upPipe(link4, cur4, fp4, key, nonce, "caps wheelf screen");
        ok(link4.capsSeen() && !link4.audioOk(), "古い受け口（caps に audio が無い）");
        link4.stop();
    }

    /** Python の本物のサーバー（tls_peer.py の偽の音）に audio pcm 48000・audio aac 48000 128・audio off を言い、行と印を突き合わせる。 */
    static void audioPeer(int port) throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) i;
        final List<String> ev = new ArrayList<>();
        final byte[] pcm = pcmSpec();
        final byte[] aac = {1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2};
        Link link = new Link(Link.tls("127.0.0.1", port, new Link.Pin() {
            public String pin() {
                return TEST_PIN;
            }
        }), new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void aframe(Audio.Frame f) {
                String d = Arrays.equals(f.aac ? aac : pcm, f.data) ? "中身ok" : "中身ちがう";
                synchronized (ev) {
                    ev.add("aframe " + f.seq + " " + f.pos + " " + f.ms + " " + f.fmt + " " + (f.k ? 1 : 0) + " " + Arrays.toString(f.lens) + " " + d);
                }
            }

            public void aend(long seq, long pos) {
                synchronized (ev) {
                    ev.add("aend " + seq + " " + pos);
                }
            }

            public void astate(String word, String value) {
                synchronized (ev) {
                    ev.add("astate " + word + (value != null ? " " + value : ""));
                }
            }
        });
        link.start();
        waitFor(link, Link.State.UP, "音: Python の TLS 受け口につながる");
        for (int i = 0; i < 100 && !link.capsSeen(); i++) Thread.sleep(20);
        ok(link.capsSeen(), "音: 受け口の caps を受けた");
        ok(link.audioOk(), "音: 受け口（tls_peer.py の偽の音）が caps に audio を言う");
        ok(link.send("audio pcm 48000"), "audio pcm 48000 を送れる");
        waitEv(ev, "aend ", 1);
        synchronized (ev) {
            eq("[astate on p48, aframe 1 0 1700000000000 p48 1 [960] 中身ok, aframe 2 480 1700000000010 p48 0 [960] 中身ok, aend 3 960]",
                    ev.toString(), "仕様 §4 の PCM の行（印が合い・中身の sha256 が合う）");
            ev.clear();
        }
        ok(link.send("audio aac 48000 128"), "audio aac 48000 128 を送れる");
        waitEv(ev, "aend ", 1);
        synchronized (ev) {
            eq("[astate on a48, aframe 4 0 1700000000000 a48 1 [5, 7] 中身ok, aend 5 2048]", ev.toString(), "仕様 §4 の AAC の行（番号は接続の中で続く）");
            ev.clear();
        }
        ok(link.send("audio off"), "audio off を送れる");
        waitEv(ev, "astate off", 1);
        synchronized (ev) {
            eq("[astate off]", ev.toString(), "audio off＝astate off");
        }
        Thread.sleep(200);
        eq(Link.State.UP, link.state(), "音の行の後もつながったまま（受け口に断られない）");
        link.stop();
    }

    /** Pump が両向きに字を流し、片方が閉じたらもう片方も閉じる（スマホの中だけの口 ⇔ スマホの中のサーバーの socket）。 */
    static void v142() throws Exception {
        java.net.InetAddress lo = java.net.InetAddress.getLoopbackAddress();
        for (int side = 0; side < 2; side++) {   // 0＝外（Link の側）が先に閉じる・1＝中（adb の口の側）が先に閉じる
            java.net.Socket[] x = pair(lo), y = pair(lo);
            final java.net.Socket x2 = x[1], y1 = y[0];
            io.github.kobaaiapps.waai.core.Pump.Handle h = io.github.kobaaiapps.waai.core.Pump.bridge(x2.getInputStream(), x2.getOutputStream(),
                    y1.getInputStream(), y1.getOutputStream(), x2, y1);
            byte[] big = new byte[300_000];   // 動画の1枚くらい（溜めより大きい）
            for (int i = 0; i < big.length; i++) big[i] = (byte) (i * 31);
            final java.net.Socket xs = x[0];
            Thread w = new Thread(() -> {
                try {
                    xs.getOutputStream().write(big);
                    xs.getOutputStream().flush();
                } catch (java.io.IOException e) {
                    throw new RuntimeException(e);
                }
            });
            w.start();
            byte[] got = new byte[big.length];
            java.io.DataInputStream yin = new java.io.DataInputStream(y[1].getInputStream());
            y[1].setSoTimeout(5000);
            yin.readFully(got);
            w.join(5000);
            eq(true, java.util.Arrays.equals(big, got), "1.42: 外 → 中へ 300KB がそのまま");
            y[1].getOutputStream().write("ok 1\n".getBytes("UTF-8"));
            y[1].getOutputStream().flush();
            x[0].setSoTimeout(5000);
            byte[] back = new byte[5];
            new java.io.DataInputStream(x[0].getInputStream()).readFully(back);
            eq("ok 1\n", new String(back, "UTF-8"), "1.42: 中 → 外へ");
            java.net.Socket first = side == 0 ? x[0] : y[1], other = side == 0 ? y[1] : x[0];
            first.close();
            other.setSoTimeout(5000);
            int r;
            try {
                r = other.getInputStream().read();
            } catch (java.net.SocketException e) {
                r = -1;   // 相手が切った（reset）も閉じた扱い
            }
            eq(-1, r, "1.42: " + (side == 0 ? "外" : "中") + "が閉じたらもう片方も閉じる");
            eq(true, h.await(5000), "1.42: 流す係が終わる " + side);
            eq(5L, h.fromB(), "1.42: 中 → 外へ流した字の数（PC から字が来たか＝電話の中だけの口が PC に届いたか）");
            eq(true, x2.isClosed() && y1.isClosed(), "1.42: 両方の socket を閉じた " + side);
        }
        // 止める＝両方閉じる（Link を止めた時）
        java.net.Socket[] x = pair(lo), y = pair(lo);
        io.github.kobaaiapps.waai.core.Pump.Handle h = io.github.kobaaiapps.waai.core.Pump.bridge(x[1].getInputStream(), x[1].getOutputStream(),
                y[0].getInputStream(), y[0].getOutputStream(), x[1], y[0]);
        h.close();
        eq(true, h.await(5000) && x[1].isClosed() && y[0].isClosed(), "1.42: close で両方閉じて係が終わる");
        eq(0L, h.fromB(), "1.42: 何も来なかった");
        // スマホの中だけの口で PC から何も来なかった（古い口が adb に残った・サーバーが古い）＝次の 1 回は tcp の口
        io.github.kobaaiapps.waai.core.Pump.Way way = new io.github.kobaaiapps.waai.core.Pump.Way();
        eq(true, way.local(), "1.42: 始めは電話の中だけの口");
        way.result(true, false);
        eq(false, way.local(), "1.42: 届かなかった次は tcp");
        eq(true, way.local(), "1.42: その次はまた電話の中だけの口（交互）");
        way.result(true, true);
        eq(true, way.local(), "1.42: 届いたら電話の中だけの口のまま");
        way.result(false, false);
        eq(true, way.local(), "1.42: tcp で届かなくても電話の中だけの口を先に");
        for (java.net.Socket s : new java.net.Socket[]{x[0], y[1]}) s.close();
        eq("localabstract:waai-remote-18777", "localabstract:" + io.github.kobaaiapps.waai.core.Pump.localName(18777), "1.42: 口の名前は受け口（pc_remote.local_name）と同じ");
    }

    /** パネルの余白＝バー（ナビ）と穴は避ける・映す間は和紙の余白（pd）を足さない。 */
    static void v145() {
        int[] sys = {0, 0, 126, 0}, cut = {80, 0, 0, 0};   // 横のスマホ: 右にナビのバー・左にカメラの穴
        eq("[80, 0, 142, 0]", java.util.Arrays.toString(Screen.boardPad(true, false, sys, cut, 16, 0)), "1.45: 映す間＝和紙なし・穴は避ける・ナビの側だけ余白（査読 重要2）");
        eq("[96, 16, 142, 16]", java.util.Arrays.toString(Screen.boardPad(false, false, sys, cut, 16, 0)), "1.45: 映さない間は今まで通り和紙の余白");
        eq("[0, 0, 142, 0]", java.util.Arrays.toString(Screen.boardPad(true, true, sys, cut, 16, 0)), "1.45: ⚙ で穴の所にも描く＝左右の穴は避けない");
        eq("[0, 90, 142, 0]", java.util.Arrays.toString(Screen.boardPad(true, true, sys, new int[]{0, 90, 0, 0}, 16, 0)),
                "1.45 査読 重要3: 上下の穴（縦向き）は帯の文字の欄に掛かる＝穴の所に描く設定でも避ける");
        eq("[96, 16, 142, 16]", java.util.Arrays.toString(Screen.boardPad(false, true, sys, cut, 16, 0)), "1.45: 映さない間は穴の所に描く設定でも避ける");
        eq("[96, 0, 166, 0]", java.util.Arrays.toString(Screen.boardPad(true, false, new int[]{40, 0, 150, 0}, cut, 16, 0)), "1.45: バーと穴の大きい方＋バーの側は余白");
        eq("[80, 30, 142, 30]", java.util.Arrays.toString(Screen.boardPad(true, false, sys, cut, 16, 30)), "1.45 査読 重要4: 角の丸みより内へ");
        eq(0, Screen.cornerSafe(0), "1.45: 角が丸くない");
        eq(30, Screen.cornerSafe(100), "1.45: 半径 100 の角は 30 内へ");
    }

    /** holeColEven の検証（角R回避・ノッチ上下隙間 == ボタン間隙間・偏り・穴無し・二重引き算防止）。 */
    static void holeColEvenOk(int[][] r, int[] band, int[][] holes, float d, int rTop, int rBot, int padTop, int padBot, String what) {
        ok(r != null, what + ": 入る");
        if (r == null) return;
        int n = r.length;
        int s = r[0][2] - r[0][0];
        int sSmall = Math.round(Screen.HOLE_SMALL_MIN_DP * d);
        int gSmall = Math.round(Screen.HOLE_SMALL_GAP_MIN_DP * d);
        int gMin = s < Math.round(Screen.HOLE_MIN_DP * d) ? gSmall : Math.round(Screen.HOLE_GAP_MIN_DP * d);
        int minOut = Math.round(4 * d), minEdge = Math.round(6 * d);
        int bw = band[2] - band[0], e = (bw - s) / 2;
        int rb = Math.min(s / 2, Math.round(14 * d));
        ok(s >= sSmall, what + ": ボタンサイズが最小以上 (" + s + ")");
        for (int i = 0; i < n; i++) {
            int[] b = r[i];
            ok(b[0] >= band[0] && b[2] <= band[2] && b[1] >= band[1] && b[3] <= band[3], what + ": " + i + " が帯内");
            eq(s, b[2] - b[0], what + ": " + i + " 幅一致");
            eq(s, b[3] - b[1], what + ": " + i + " 正方形");
        }
        // 上下端の角R回避と最小余白
        int topPadInBand = r[0][1] - band[1];
        int botPadInBand = band[3] - r[n - 1][3];
        ok(topPadInBand >= minOut && padTop + topPadInBand >= minEdge, what + ": 上端余白 (" + topPadInBand + ")");
        ok(botPadInBand >= minOut && padBot + botPadInBand >= minEdge, what + ": 下端余白 (" + botPadInBand + ")");
        int topWin = padTop + topPadInBand, botWin = padBot + botPadInBand;
        if (rTop > rb && e + rb < rTop && topWin + rb < rTop) {
            ok(Math.hypot(rTop - (e + rb), rTop - (topWin + rb)) + rb <= rTop + 1e-6, what + ": 上角R回避");
        }
        if (rBot > rb && e + rb < rBot && botWin + rb < rBot) {
            ok(Math.hypot(rBot - (e + rb), rBot - (botWin + rb)) + rb <= rBot + 1e-6, what + ": 下角R回避");
        }
        if (holes == null || holes.length == 0) {
            if (n >= 2) {
                int g = r[1][1] - r[0][3];
                ok(g >= gMin, what + ": 隙間 >= gMin (" + g + ")");
                for (int i = 2; i < n; i++) eq(g, r[i][1] - r[i - 1][3], what + ": ボタン間等間隔 " + i);
            }
        } else if (holes.length == 1) {
            int hTop = holes[0][1], hBot = holes[0][3];
            int span = hBot - hTop;
            if (span >= Math.round(120 * d)) {
                int trim = Math.min(Math.round(16 * d), span / 6);
                hTop += trim;
                hBot -= trim;
            }
            int k = 0;
            while (k < n && r[k][3] <= hTop) k++;
            for (int i = k; i < n; i++) ok(r[i][1] >= hBot, what + ": 下側ボタン " + i + " が穴の下");
            int g = -1;
            if (k > 0) g = hTop - r[k - 1][3];
            if (k < n) {
                int gb = r[k][1] - hBot;
                if (g < 0) g = gb;
                else eq(g, gb, what + ": ノッチ上隙間 == ノッチ下隙間");
            }
            ok(g >= gMin, what + ": ノッチ隙間 >= gMin (" + g + ")");
            for (int i = 1; i < k; i++) eq(g, r[i][1] - r[i - 1][3], what + ": 上区間ボタン間隙間 == ノッチ隙間");
            for (int i = k + 1; i < n; i++) eq(g, r[i][1] - r[i - 1][3], what + ": 下区間ボタン間隙間 == ノッチ隙間");
        }
    }

    static void v178() {
        // 1. スマホ相当 (padTop=padBot=0, rTop=rBot=77)
        float zf = 1.8375f;
        int zfTrim = Math.min(Math.round(16 * zf), (766 - 315) / 6);
        int zfTop = 315 + zfTrim, zfBot = 766 - zfTrim;
        int[] bandZf0 = {2159, 0, 2246, 1080};
        int[][] holeZf0 = {{2159, 315, 2246, 766}};
        int[][] rz0 = Screen.holeColEven(bandZf0, holeZf0, zf, 5, 77, 77, 0, 0);
        holeColEvenOk(rz0, bandZf0, holeZf0, zf, 77, 77, 0, 0, "1.78 ZenFone 5 (pad=0)");
        ok(rz0[2][3] <= zfTop && rz0[3][1] >= zfBot, "1.78 ZenFone 5: 上3・下2");
        eq(zfTop - rz0[2][3], rz0[3][1] - zfBot, "1.78 ZenFone 5: ノッチ上下隙間一致");
        eq(zfTop - rz0[2][3], rz0[1][1] - rz0[0][3], "1.78 ZenFone 5: ノッチ隙間 == ボタン間隙間");

        // 2. スマホ相当 (padTop=72, padBot=22)
        int[] bandZfP = {2159, 0, 2246, 1080 - 72 - 22};
        int[][] holeZfP = {{2159, 315 - 72, 2246, 766 - 72}};
        int[][] rzP = Screen.holeColEven(bandZfP, holeZfP, zf, 5, 40, 40, 72, 22);
        holeColEvenOk(rzP, bandZfP, holeZfP, zf, 40, 40, 72, 22, "1.78 ZenFone 5 (pad=72/22)");

        // 3. スマホスマホ相当 (padTop=padBot=31, rTop=rBot=104)
        float x7 = 2.6f;
        int[] bandX7 = {2582, 0, 2712, 1220 - 62};
        int[][] holeX7 = {{2582, 577 - 31, 2712, 643 - 31}};
        int[][] rx7 = Screen.holeColEven(bandX7, holeX7, x7, 5, 104, 104, 31, 31);
        holeColEvenOk(rx7, bandX7, holeX7, x7, 104, 104, 31, 31, "1.78 Phone A X7 Pro");
        eq(120, rx7[0][2] - rx7[0][0], "1.78 Phone A X7 Pro: サイズ 120px");
        eq(36, rx7[1][1] - rx7[0][3], "1.78 Phone A X7 Pro: 隙間 36px");
        eq(36, holeX7[0][1] - rx7[1][3], "1.78 Phone A X7 Pro: ノッチ上隙間 == 36px");
        eq(36, rx7[2][1] - holeX7[0][3], "1.78 Phone A X7 Pro: ノッチ下隙間 == 36px");

        // 4. スマホスマホ相当（小パンチホール）
        float f7 = 3.0f;
        int[] bandF7 = {0, 0, 138, 1200 - 48};
        int[][] holeF7 = {{0, 580 - 24, 138, 620 - 24}};
        int[][] rf7 = Screen.holeColEven(bandF7, holeF7, f7, 5, 90, 90, 24, 24);
        holeColEvenOk(rf7, bandF7, holeF7, f7, 90, 90, 24, 24, "1.78 Phone A F7 小パンチホール");

        // 5. 穴が上寄りに偏るケース（上1・下4）
        int[][] holeSkew = {{2582, 170, 2712, 240}};
        int[][] rSkew = Screen.holeColEven(bandX7, holeSkew, x7, 5, 104, 104, 31, 31);
        holeColEvenOk(rSkew, bandX7, holeSkew, x7, 104, 104, 31, 31, "1.78 穴が上寄り");
        ok(rSkew[0][3] <= 170 && rSkew[1][1] >= 240, "1.78 穴が上寄り: 上1・下4");

        // 6. 穴無しケース（中央寄せ）
        int[][] rNone = Screen.holeColEven(bandX7, new int[0][], x7, 5, 104, 104, 31, 31);
        holeColEvenOk(rNone, bandX7, new int[0][], x7, 104, 104, 31, 31, "1.78 穴無し");
        int freeTop = rNone[0][1] - bandX7[1], freeBot = bandX7[3] - rNone[4][3];
        ok(Math.abs(freeTop - freeBot) <= 1, "1.78 穴無し: 上下中央寄せ (" + freeTop + " vs " + freeBot + ")");

        // 7. 二重引き算防止（padTop が大きい時に上端余白が過剰に増えないこと）
        float d2 = 2.0f;
        int[] bandNoDup = {0, 0, 120, 1200};
        int[][] holeNoDup = {{0, 340, 120, 1150}};
        int[][] rPad0 = Screen.holeColEven(bandNoDup, holeNoDup, d2, 3, 100, 100, 0, 0);
        int[][] rPadBig = Screen.holeColEven(bandNoDup, holeNoDup, d2, 3, 100, 100, 100, 100);
        holeColEvenOk(rPad0, bandNoDup, holeNoDup, d2, 100, 100, 0, 0, "1.78 二重引き算比較 pad=0");
        holeColEvenOk(rPadBig, bandNoDup, holeNoDup, d2, 100, 100, 100, 100, "1.78 二重引き算防止 pad=100");
        ok(rPadBig[0][1] >= Math.round(4 * d2) && rPadBig[0][1] < rPad0[0][1],
                "1.78 二重引き算防止: padTop=100 の上端余白 (" + rPadBig[0][1] + ") が pad=0 (" + rPad0[0][1] + ") より小さく過剰に増えない");
        ok((rPadBig[0][2] - rPadBig[0][0]) >= (rPad0[0][2] - rPad0[0][0]),
                "1.78 二重引き算防止: padTop が大きい時は既定退避の重複分を削ってボタンサイズを保てる");

        // 8. 6個配置（音ボタン追加・1-①・ZF5 角R回避＋ノッチ寄せ）
        int[][] rz6 = Screen.holeColEven(bandZf0, holeZf0, zf, 6, 77, 77, 0, 0);
        holeColEvenOk(rz6, bandZf0, holeZf0, zf, 77, 77, 0, 0, "1.78.1 ZenFone 5 6個 (pad=0)");
        eq(6, rz6.length, "1.78.1 ZenFone 5 6個: 件数");
        eq(79, rz6[0][2] - rz6[0][0], "1.78.1 ZenFone 5 6個: サイズ 79px (43dp)");
        eq(Math.round(43 * zf), rz6[0][2] - rz6[0][0], "1.78.1 ZenFone 5 6個: 43dp 相当");
        ok(rz6[2][3] <= zfTop && rz6[3][1] >= zfBot, "1.78.1 ZenFone 5 6個: 上3・下3対称");
        ok(rz6[0][1] >= 50 && (1080 - rz6[5][3]) >= 50, "1.78.1 ZenFone 5 6個: 上下角Rから50px以上退避 (" + rz6[0][1] + "/" + (1080 - rz6[5][3]) + ")");

        int[][] rx7_6 = Screen.holeColEven(bandX7, holeX7, x7, 6, 104, 104, 31, 31);
        holeColEvenOk(rx7_6, bandX7, holeX7, x7, 104, 104, 31, 31, "1.78 Phone A X7 Pro 6個");
        eq(6, rx7_6.length, "1.78 Phone A X7 Pro 6個: 件数");
        ok(rx7_6[2][3] <= holeX7[0][1] && rx7_6[3][1] >= holeX7[0][3], "1.78 Phone A X7 Pro 6個: 上3・下3対称");

        int[][] rf7_6 = Screen.holeColEven(bandF7, holeF7, f7, 6, 90, 90, 24, 24);
        holeColEvenOk(rf7_6, bandF7, holeF7, f7, 90, 90, 24, 24, "1.78 Phone A F7 6個");
        eq(6, rf7_6.length, "1.78 Phone A F7 6個: 件数");
        ok(rf7_6[2][3] <= holeF7[0][1] && rf7_6[3][1] >= holeF7[0][3], "1.78 Phone A F7 6個: 上3・下3対称");
    }

    /**
     * PC のように住所が日によって変わる PC では、スマホに前から保存してある住所（primary・saved）が
     * 古い網（10.0.132.x）のままで、今の接続で PC が知らせた住所（live＝10.0.41.25・Tailscale）が QR に入らず、
     * 新しいスマホが「保留（未接続）」になった。live があれば live が先。
     */
    static void v179BulkAddr() {
        List<Addrs.Cand> live = Addrs.parse("addrs wifi=10.0.41.25 ts=100.64.0.14");
        ok(live.size() == 2, "1.79: 試験の前提 live は 2 件");
        // 実機の再現: 保存の primary・saved が古い家の網 → live の拠点の網を選ぶ
        eq("10.0.41.25", BulkClient.pickBulkAddr("10.0.132.25", "wifi=10.0.132.25;ts=100.64.0.14", live, false),
                "1.79: primary が古い LAN・live に別の LAN → live の LAN");
        eq("10.0.41.25", BulkClient.pickBulkAddr(null, "wifi=10.0.132.26", live, false),
                "1.79: primary なし・saved が古い LAN → live の LAN");
        // Tailscale 側も同じ考え（保存の ts が古い・live に今の ts）
        eq("100.64.0.14", BulkClient.pickBulkAddr("100.64.0.90", "ts=100.64.0.90", live, true),
                "1.79: primary の ts が古い・live に別の ts → live の ts");
        // サーバーは「今の住所」を先頭・「前にもう一方の拠点で開けた住所」を2つ目に並べる（pc_remote.addrs_line）
        // ＝primary が live の2つ目（前の拠点）に残っていても、先頭の今の住所を選ぶ
        List<Addrs.Cand> two = Addrs.parse("addrs wifi=10.0.41.25 wifi=10.0.132.26 ts=100.64.0.14");
        eq("10.0.41.25", BulkClient.pickBulkAddr("10.0.132.26", null, two, false),
                "1.79: primary が live の2つ目（前の拠点）でも live の先頭（今）");
        eq("10.0.41.25", BulkClient.pickBulkAddr("10.0.41.25", null, two, false),
                "1.79: primary が live の先頭と同じならそのまま");
        eq("10.0.41.25", BulkClient.pickBulkAddr(null, null, two, false), "1.79: primary なしは live の先頭の LAN");
        // live が無い・空・その種類が無い時は今まで通り primary → saved
        eq("10.0.132.25", BulkClient.pickBulkAddr("10.0.132.25", "wifi=10.0.132.26", null, false),
                "1.79: live が null なら primary");
        eq("10.0.132.25", BulkClient.pickBulkAddr("10.0.132.25", null, new ArrayList<Addrs.Cand>(), false),
                "1.79: live が空なら primary");
        eq("10.0.132.26", BulkClient.pickBulkAddr(null, "wifi=10.0.132.26;ts=100.64.0.14", null, false),
                "1.79: live が無く primary も無ければ saved の LAN");
        eq("10.0.132.25", BulkClient.pickBulkAddr("10.0.132.25", null, Addrs.parse("addrs ts=100.64.0.14"), false),
                "1.79: live にその種類（LAN）が無ければ primary");
        eq("100.64.0.14", BulkClient.pickBulkAddr(null, "wifi=10.0.132.26;ts=100.64.0.14", null, true),
                "1.79: ts も live が無ければ saved");
        // 取り違え防止: wantTs=false に ts を・wantTs=true に LAN を返さない
        eq(null, BulkClient.pickBulkAddr("100.64.0.14", null, Addrs.parse("addrs ts=100.64.0.14"), false),
                "1.79: LAN を求めて ts は返さない");
        eq(null, BulkClient.pickBulkAddr("10.0.41.25", null, Addrs.parse("addrs wifi=10.0.41.25"), true),
                "1.79: ts を求めて LAN は返さない");
    }

    /** Step 1: Out.canCliAuth2 / sessions 10・Out.canVouch / Out.vouch・Link の vouch/cliauth2/vouched/vouchoked/agentsExpired。 */
    static void v179() throws Exception {
        final boolean[] auth = {true}, auth2 = {false}, vouchCap = {false}, usbVouch = {true}, admCap = {false}, usbAdm = {false};
        FakeTcp usb = new FakeTcp() {
            public boolean vouch() { return usbVouch[0]; }
            public boolean vouchAdm() { return usbAdm[0]; }
        };
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() { return true; }
            public boolean conv() { return true; }
            public boolean convSay() { return true; }
            public boolean cliLive() { return true; }
            public boolean cliAgy() { return true; }
            public boolean cliAuth() { return auth[0]; }
            public boolean cliAuth2() { return auth2[0]; }
            public boolean vouch() { return vouchCap[0]; }
            public boolean vouchAdm() { return admCap[0]; }
        };
        Out o = new Out(usb, wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        ok(!o.canVouch(), "道なしは canVouch 偽");
        eq(Out.Res.DOWN, o.vouch("vouch q01234567 a 60"), "道なしは DOWN");

        o.setRoute(Out.Route.BT);
        o.setSide(new FakeTcp() { public boolean vouch() { return true; } public boolean vouchAdm() { return true; } });
        ok(!o.canVouch(), "Bluetooth は canVouch 偽");
        ok(!o.canVouchAdm(), "1.75.1: Bluetooth は canVouchAdm 偽");
        eq(Out.Res.DOWN, o.vouch("vouch q01234567 a 60"), "Bluetooth では絶対送らない");

        o.setRoute(Out.Route.USB);
        ok(o.canVouch(), "USB + vouch cap は canVouch 真（PC 側と一致）");
        ok(!o.canVouchAdm(), "1.75.1: USB で vouchadm が無ければ偽");
        usbAdm[0] = true;
        ok(o.canVouchAdm(), "1.75.1: USB で vouch + vouchadm なら真");
        usbAdm[0] = false;
        eq(Out.Res.OK, o.vouch("vouch q01234567 a 60"), "USB + vouch cap は送れる");
        usbVouch[0] = false;
        ok(!o.canVouch(), "USB で vouch cap なしは canVouch 偽");
        eq(Out.Res.DOWN, o.vouch("vouch q01234567 a 60"), "USB で vouch cap なしは DOWN");
        usbVouch[0] = true;

        o.setRoute(Out.Route.WIFI);
        ok(!o.canCliAuth2(), "cliauth2 なし＝canCliAuth2 偽");
        eq(Out.Res.DOWN, o.conv("sessions 10"), "cliauth2 なしへは sessions 10 を送らない");
        auth2[0] = true;
        ok(o.canCliAuth2(), "cliauth2 あり＝canCliAuth2 真");
        eq(Out.Res.OK, o.conv("sessions 10"), "cliauth2 ありへは sessions 10 を送る");
        eq(Out.Res.DOWN, o.conv("sessions 11"), "未知の sessions 11 は送らない");
        auth[0] = false;
        ok(!o.canCliAuth2(), "cliauth が無ければ sessions 10 も使わない");
        eq(Out.Res.DOWN, o.conv("sessions 10"), "cliauth が無ければ sessions 10 を送らない");

        ok(!o.canVouch(), "vouch cap なし＝canVouch 偽");
        eq(Out.Res.DOWN, o.vouch("vouch q01234567 a 60"), "vouch cap なしへは DOWN");
        vouchCap[0] = true;
        ok(o.canVouch(), "Wi-Fi + vouch cap＝canVouch 真");
        ok(!o.canVouchAdm(), "1.75.1: vouchadm の印なし＝canVouchAdm 偽（canVouch は真）");
        admCap[0] = true;
        ok(o.canVouchAdm(), "1.75.1: vouch + vouchadm＝canVouchAdm 真");
        vouchCap[0] = false;
        ok(!o.canVouchAdm(), "1.75.1: vouch が無ければ vouchadm だけでは偽");
        vouchCap[0] = true;
        eq(Out.Res.OK, o.vouch("vouch q01234567 key 60"), "vouch 行を送る");
        eq(Out.Res.OK, o.vouch("vouchok q01234567 1234"), "vouchok 行を送る");
        eq(Out.Res.DOWN, o.vouch("other q01234567 1"), "許可外プレフィックスは送らない");
        eq(Out.Res.DOWN, o.vouch("vouch q01234567\nbad 60"), "改行入りは送らない");
        o.setEditing(true);
        ok(!o.canVouch(), "編集中は canVouch 偽");
        ok(!o.canVouchAdm(), "1.75.1: 編集中は canVouchAdm 偽");
        eq(Out.Res.EDITING, o.vouch("vouch q01234567 key 60"), "編集中は EDITING");

        // Link: caps vouch / cliauth2, vouched / vouchoked / agentsExpired
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 9);
        final String nonce = "101112131415161718191a1b1c1d1e1f";
        final java.util.concurrent.LinkedBlockingQueue<String> got = new java.util.concurrent.LinkedBlockingQueue<>();
        Link.Listener ll = new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
            public void agentsNoLogin(java.util.Set<String> kinds) {
                got.add("nl:" + kinds);
            }
            public void agentsExpired(java.util.Set<String> kinds) {
                got.add("ex:" + kinds);
            }
            public void agents(java.util.Map<String, Boolean> avail) {
                got.add("ag:" + avail);
            }
            public void vouched(String dev, String word) {
                got.add("vouched:" + dev + ":" + word);
            }
            public void vouchoked(String dev, String word, int left) {
                got.add("vouchoked:" + dev + ":" + word + ":" + left);
            }
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link = pipeLink(key, cur, fromPhone, ll);
        upPipe(link, cur, fromPhone, key, nonce, "caps vouch clilive cliagy cliauth cliauth2");
        ok(link.vouchOk() && link.cliAuth2Ok(), "caps の vouch・cliauth2 を読む");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(signedLine(key, nonce, "agents claude,3 gemini,2 codex,1"));
        w.write(signedLine(key, nonce, "vouched q01234567 ok"));
        w.write(signedLine(key, nonce, "vouchoked q01234567 wrong 2"));
        w.write(signedLine(key, nonce, "vouchoked q01234567 ok"));
        cur[0].feed(w.toByteArray());
        java.util.concurrent.TimeUnit sec = java.util.concurrent.TimeUnit.SECONDS;
        eq("nl:[gemini]", got.poll(3, sec), "noLogin");
        eq("ex:[claude]", got.poll(3, sec), "expired");
        eq("ag:{claude=true, gemini=true, codex=true}", got.poll(3, sec), "agents");
        eq("vouched:q01234567:ok", got.poll(3, sec), "vouched");
        eq("vouchoked:q01234567:wrong:2", got.poll(3, sec), "vouchoked wrong 2");
        eq("vouchoked:q01234567:ok:-1", got.poll(3, sec), "vouchoked ok");
        cur[0].feed("vouched q01234567 ok 0000000000000000000000000000000000000000000000000000000000000000\n".getBytes(StandardCharsets.UTF_8));
        waitFor(link, Link.State.BADKEY, "署名不正な vouched は BADKEY");
        link.stop();

        Link link2 = pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        upPipe(link2, cur, fromPhone, key, nonce, "caps clilive cliagy");
        ok(!link2.vouchOk() && !link2.cliAuth2Ok(), "caps に無い時は false");
        link2.stop();
    }

    /** Out.conv は cli opts・cli new2 をそれぞれの caps でだけ通す（古いサーバーは知らない行で接続ごと切る）・Link の caps の読み。 */
    static void cliOpts177() throws Exception {
        final boolean[] opts = {false}, new2 = {false}, cli = {true};
        FakeTcp usb = new FakeTcp();
        FakeTcp wifi = new FakeTcp() {
            public boolean choices() { return true; }
            public boolean conv() { return true; }
            public boolean convSay() { return true; }
            public boolean cliLive() { return cli[0]; }
            public boolean cliOpts() { return opts[0]; }
            public boolean cliNew2() { return new2[0]; }
        };
        Out o = new Out(usb, wifi, new FakeBt(), run128(), clock128(new long[]{0}));
        o.setRoute(Out.Route.WIFI);
        String ask = "cli opts ccli", mk = "cli new2 ccli abc - - ask def";
        ok(!o.canCliOpts(), "cliopts・clinew2 が無い＝canCliOpts 偽");
        eq(Out.Res.OK, o.conv("cli dirs"), "今の cli の行は通る");
        eq(Out.Res.OK, o.conv("cli new ccli abc def"), "cli new は今のまま通る");
        eq(Out.Res.DOWN, o.conv(ask), "cliopts が無い受け口へ cli opts を送らない");
        eq(Out.Res.DOWN, o.conv(mk), "clinew2 が無い受け口へ cli new2 を送らない");
        opts[0] = true;
        ok(!o.canCliOpts(), "cliopts だけでは canCliOpts 偽（両方が要る）");
        eq(Out.Res.OK, o.conv(ask), "cliopts があれば cli opts は通る");
        eq(Out.Res.DOWN, o.conv(mk), "cliopts だけでは cli new2 は送らない");
        opts[0] = false;
        new2[0] = true;
        ok(!o.canCliOpts(), "clinew2 だけでは canCliOpts 偽");
        eq(Out.Res.DOWN, o.conv(ask), "clinew2 だけでは cli opts は送らない");
        eq(Out.Res.OK, o.conv(mk), "clinew2 があれば cli new2 は通る");
        opts[0] = true;
        ok(o.canCliOpts(), "両方あれば canCliOpts 真");
        cli[0] = false;
        ok(!o.canCliOpts(), "clilive が無ければ canCliOpts 偽");
        eq(Out.Res.DOWN, o.conv(ask), "clilive が無ければ cli opts も送らない");
        eq(Out.Res.DOWN, o.conv(mk), "clilive が無ければ cli new2 も送らない");
        eq(Out.Res.DOWN, o.conv("cli dirs"), "clilive が無ければ cli dirs も送らない");

        // Link: caps の cliopts・clinew2（clilive が前提・接続ごとに読み直す）
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 11);
        final String nonce = "101112131415161718191a1b1c1d1e2f";
        Link.Listener ll = new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        Link link = pipeLink(key, cur, fromPhone, ll);
        upPipe(link, cur, fromPhone, key, nonce, "caps clilive cliagy cliopts clinew2");
        ok(link.cliOptsOk() && link.cliNew2Ok(), "caps の cliopts・clinew2 を読む");
        link.stop();
        Link link2 = pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        upPipe(link2, cur, fromPhone, key, nonce, "caps clilive cliagy cliopts");
        ok(link2.cliOptsOk() && !link2.cliNew2Ok(), "cliopts だけ言う受け口");
        link2.stop();
        Link link3 = pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        upPipe(link3, cur, fromPhone, key, nonce, "caps clilive cliagy");
        ok(!link3.cliOptsOk() && !link3.cliNew2Ok(), "caps に無い（古い受け口）は false");
        link3.stop();
        Link link4 = pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        upPipe(link4, cur, fromPhone, key, nonce, "caps cliopts clinew2");
        ok(!link4.cliOptsOk() && !link4.cliNew2Ok(), "clilive が無ければ読まない");
        link4.stop();
    }

    /** つながった socket の対（試験用・loopback）。 */
    static java.net.Socket[] pair(java.net.InetAddress lo) throws Exception {
        try (java.net.ServerSocket ss = new java.net.ServerSocket(0, 1, lo)) {
            java.net.Socket a = new java.net.Socket(lo, ss.getLocalPort());
            java.net.Socket b = ss.accept();
            return new java.net.Socket[]{a, b};
        }
    }

    static void waitEv(List<String> ev, String prefix, int n) throws Exception {
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (ev) {
                int c = 0;
                for (String s : ev) if (s.startsWith(prefix)) c++;
                if (c >= n) return;
            }
            Thread.sleep(20);
        }
    }

    static void waitFor(Link l, Link.State s, String what) throws Exception {
        long end = System.currentTimeMillis() + 6000;
        while (System.currentTimeMillis() < end) {
            if (l.state() == s) {
                ok(true, what);
                return;
            }
            Thread.sleep(20);
        }
        throw new AssertionError("時間切れ: " + what + "（今 " + l.state() + "）");
    }
}
