package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.regex.Pattern;

/**
 * PC のサーバーへのつなぎ（Android に頼らない・裏の thread 2本）。道（USB＝127.0.0.1・Wi-Fi＝PC の拠点の住所）と TLS は Dialer が決める。
 * - TLS の証明書の値が違えば BADPIN（pair のやり直し）。
 * - つながったらサーバーの合言葉（32字の16進）を読み、1行ごとに印を付けて送る。通し番号はつなぐたびに 1 から。
 * - **サーバーの返事（ok・released）の印を確かめ、合った時だけ「つながった」にする**（スマホの上の悪いアプリが 127.0.0.1 の番号を
 *   先に取って偽のサーバーになっても、鍵を知らないので印を作れない）。印の合わない返事が来たら切る。
 * - 何も送る物が無ければ pingMs ごとに ping（サーバーは数秒何も来ないと全部離して切る）。間隔は戻らない時計で測る。
 * - 切れている間の命令は捨てる（つながり直した時に古いクリックを打たない）。
 * - 動きは列の一番後ろの入れ物へ足してまとめて1行。後ろが命令なら新しい入れ物を積む＝動きが前の命令を追い越さない（巡目）。
 */
public final class Link {
    public enum State { NOKEY, DOWN, UP, BADKEY, BADTIME, BADPIN }

    /** つなぎ方（道ごと）。raw はまだつないでいない socket（Wi-Fi は Wi-Fi の網に結んだ物）・where が null なら今は行き先が無い。 */
    public interface Dialer {
        Socket raw() throws IOException;

        SocketAddress where();

        /** つないだ socket の上に TLS を載せる（試験の素の道はそのまま返す）。 */
        Socket secure(Socket connected) throws IOException;

        /**
         * 今の住所に届かなかった時、次の where() がこの一巡でまだ試していない別の住所を返すか。
         * 真なら Link は retryMs 寝ずにすぐ次を試す（届かない住所 1 つごとに 1 秒待っていた）。一巡し終えたら偽＝今まで通り寝る（詰めて回らない）。
         */
        default boolean another() {
            return false;
        }

        /**
         * 行き先 to の代わりに、いくつかの候補を
         * 少しずつずらして並べて叩き、先に届いた候補へつないだ socket を返す（選んだ候補は Dialer が覚える＝secure がその住所で握る）。
         * null＝並べない（今まで通り raw を to へつなぐ）。届かなければ投げる。
         */
        default Socket raced(SocketAddress to, int ms) throws IOException {
            return null;
        }
    }

    /** 別の住所をすぐ試す前の小さな間（詰めて回らない・stop を見る）。 */
    public static final long NEXT_ADDR_MS = 50;

    /** 素の TCP（試験だけ）。 */
    public static Dialer plain(final String host, final int port) {
        return new Dialer() {
            public Socket raw() {
                return new Socket();
            }

            public SocketAddress where() {
                return new InetSocketAddress(host, port);
            }

            public Socket secure(Socket s) {
                return s;
            }
        };
    }

    public interface Pin {
        String pin();
    }

    /** TLS（証明書の値で固定）。host は 127.0.0.1（USB）か PC の拠点の住所。 */
    public static Dialer tls(final String host, final int port, final Pin pin) {
        return new Dialer() {
            public Socket raw() {
                return new Socket();
            }

            public SocketAddress where() {
                return host == null ? null : new InetSocketAddress(host, port);
            }

            public Socket secure(Socket s) throws IOException {
                return Tls.wrap(s, host, port, pin.pin(), 3000);
            }
        };
    }

    public interface Creds {
        String dev();

        byte[] key();
    }

    public interface Listener {
        void state(State s);

        /** サーバーが押したままを時間切れで離した。 */
        void released();

        /** サーバーが今の住所を知らせた（署名を確かめた後・形の正しい物だけ）。 */
        default void addrs(java.util.List<Addrs.Cand> told) {
        }

        /**
         * PC が名乗った（鍵の通った後・署名を確かめた後・id は形を確かめた物・名前は形が違えば null）。key＝その接続で通った鍵
         * （スマホの側の: 1台目を書き替えた直後に古い接続が名乗っても、今の鍵と違えば覚えない）。
         */
        default void host(String id, String label, byte[] key) {
        }

        /** チャットの選択肢が来た・消えた（none）（署名を確かめた後）。 */
        default void choices(Choice c) {
        }

        /** choose の答えの訳（ok・gone・old・window・bad）。 */
        default void answer(long id, int n, String code) {
        }

        /** 返事のカードが来た・中身が変わった（署名を確かめた後）。 */
        default void reply(Reply r) {
        }

        /** 今出ている返事のカードの並び（新しい順・空＝無い）。 */
        default void replies(long[] ids) {
        }

        /** say（スマホで書いた文）の訳。 */
        default void said(long id, String code) {
        }

        /** 書くパネルの空の「送る」（hint -）の訳。 */
        default void hinted(String code) {
        }

        /** said と、その直前の hinttext の字（送った候補の頭・無ければ null）。Link はこちらを呼ぶ。 */
        default void said(long id, String code, String head) {
            said(id, code);
        }

        /** hinted と、その直前の hinttext の字（無ければ null）。Link はこちらを呼ぶ。 */
        default void hinted(String code, String head) {
            hinted(code);
        }

        /** 映している PC のカーソル（署名を確かめた後・隠れている時は shape が null）。 */
        default void cursor(Screen.Cur c) {
        }

        /** 同じ PC を映している別の端末の数が変わった。 */
        default void peers(int n) {
        }

        /** 別の端末のパッドの2本指の拡大（千分率・映している時だけ来る）。 */
        default void zoom(int milli) {
        }

        /** caps の行を受けた（mates＝サーバーが mates の行を送るか）。 */
        default void caps(boolean mates) {
        }

        /** 今この PC につながっている別の端末の名前と役（サーバーの mates の行・変わった時だけ・誰もいないままなら来ない）。 */
        default void mates(java.util.Map<String, String> devs) {
        }

        /** PC の画面の並び（サーバーの mons の行・変わった時だけ・1 枚のままなら来ない）。 */
        default void mons(Screen.Mons m) {
        }

        /** 会話のパネルの行（署名を確かめた後・形の正しい物だけ）。 */
        default void convList(java.util.List<Conv.Item> items) {
        }

        default void convStart(String lid, int gen) {
        }

        default void convBlock(Conv.Block b) {
        }

        default void convState(int gen, String state) {
        }

        /** 前の方の塊（cbo）。 */
        default void convOlder(Conv.Block b) {
        }

        /** 前の方の頼みの終わり（cme・語＝more・top・gone・bad・no）。 */
        default void convMoreEnd(int gen, long seq, String word) {
        }

        default void fronted(String lid, String word) {
        }

        /** サーバー（caps topen）: ターミナルのウィンドウで開いた訳（how＝attach・resume・fork か null）。 */
        default void topened(String lid, String word, String how) {
        }

        /** 「自動で再起動」の入り切りの訳（ok・refused・error・nosh）。 */
        default void kad(String lid, String word) {
        }

        /** 会話ごとのオンライン・オフライン（pres の行）。 */
        default void convPres(Presence.Line l) {
        }

        /** 会話ごとの自動で再起動（ka の行・state は KeepAlive.NONE・OFF・ON）。 */
        default void convKa(String lid, int state) {
        }

        /** 会話の呼び名（al の行・null＝消えた）。 */
        default void convAlias(String lid, String alias) {
        }

        /** 直前の利用者の発言は作業中に送った発言（cbq の行）。 */
        default void convQueued(int gen, long seq) {
        }

        /** 会話の呼び名を付けた／消した訳（ok・bad・stale）。 */
        default void aliasd(String lid, String word) {
        }

        /** 会話のパネルから打った訳（head＝送った候補の頭・無ければ null）。 */
        default void csaid(String lid, String word, String head) {
        }

        /** 会話の転送の訳（from＝送り元・to＝送り先の local_id・word＝ok・queued・full・nocan・same・denied・ほかは csay の語）。 */
        default void cfwdd(String from, String to, String word) {
        }

        /** この PC で使えるエージェント（種類 → 使えるか・サーバーの並び順）。 */
        default void agents(java.util.Map<String, Boolean> avail) {
        }

        /** agents の行のうち、入っているがログインしていない種類（agents の直前に来る）。 */
        default void agentsNoLogin(java.util.Set<String> kinds) {
        }

        /** agents の行のうち、ログイン切れの種類（値 3・agents の直前に来る）。 */
        default void agentsExpired(java.util.Set<String> kinds) {
        }

        /** 一括連携の保証（vouch）の返事。 */
        default void vouched(String dev, String word) {
        }

        /** 一括連携の確認番号照合（vouchok）の返事（left は誤り時の残り回数、省略時は -1）。 */
        default void vouchoked(String dev, String word, int left) {
        }

        /** エージェントと始めた新しい会話の訳（lid は ok の時だけ）。 */
        default void anewed(String kind, String lid, String word) {
        }

        /** CLI の会話の行（署名を外した「cli …」・形は Conv.cli* で読む）。 */
        default void cli(String body) {
        }

        /** 種類ごとの「できる事の表」の 1 行（署名を外した「cap <種類> <鍵>=<値> …」・形は Caps で読む・caps に clicap の接続だけ）。 */
        default void cliCap(String body) {
        }

        /** 会話のカードごとの「できる事」の 1 行（署名を外した「can <local_id> <語のリスト>」・形は Can で読む・caps に clicap の接続だけ）。 */
        default void cliCan(String body) {
        }

        /** 物の中身の運びの 1 行（oput・odat・oend・oerr・署名を確かめた後・形の正しい物だけ・caps に objs の接続だけ）。 */
        default void obj(Objs.Ev ev) {
        }

        /** 会話 1 本の素性（sm の行・署名を確かめた後・形の正しい物だけ・caps に smeta の接続だけ・一覧に無い会話の分は持ち主が捨てる）。 */
        default void convMeta(ListGroup.Meta m) {
        }

        /** 手で分けるプロジェクトの行（projs・pj・pjx・pa・projd・署名を確かめた後・形の正しい物だけ・caps に proj の接続だけ）。 */
        default void proj(Proj.Ev ev) {
        }

        /** 会話のアーカイブの行（archs・ar・arx・署名を確かめた後・形の正しい物だけ・caps に arch の接続だけ）。 */
        default void arch(Arch.Ev ev) {
        }

        /** 会話のサイドバーの行（ctx・todo・term・署名を確かめた後・形の正しい物だけ・caps に side の接続だけ）。 */
        default void side(Side.Ev ev) {
        }

        /** サーバーの預かりの行（署名を確かめた後・署名を外した「q …」「qn …」「qed …」・形は SrvQ で読む・caps に srvq の接続だけ）。 */
        default void srvq(String body) {
        }

        /** 通知の差の行（署名を確かめた後・署名を外した「nt …」「nx …」「ne」・形は Note で読む）。 */
        default void note(String body) {
        }

        /** 送ったファイルの訳（path は ok の時だけ＝PC に置いた場所）。 */
        default void fsaved(int fid, String word, String path) {
        }

        /** 会話のパネルの「/」の一覧（署名を確かめた後・形の正しい物だけ・items が null＝前に受けた物と同じ）。 */
        default void slash(Slash.Got got) {
        }

        /** 見ている会話の今のモデル・エフォート（署名を確かめた後・形の正しい物だけ）。 */
        default void cmodel(Model.Cur c) {
        }

        /** モデル・エフォートを替えた訳。 */
        default void cmsaid(String lid, String word) {
        }

        /** 見ている会話の替え方（cmt の行・how は Model.howOk を通った物）。 */
        default void cmhow(String lid, String how) {
        }

        /** 見ている会話の今の権限と、今選べる権限（cmp の行）。 */
        default void cmperm(Model.Perm p) {
        }

        /** ターミナルの行（tok・terr・tout・tend・署名を確かめた後・形の正しい物だけ）。 */
        default void term(Term.Ev ev) {
        }

        /** 使用量（「usage -」は at 0）。 */
        default void usage(Model.Usage u) {
        }

        /** PC の前のウィンドウが Claude のアプリか（fg の行・変わった時と接続の最初に来る）。 */
        default void fg(boolean on) {
        }

        /** 「Claude の時だけ打つ」字（text … c）を、前のウィンドウが Claude でなかったのでサーバーが打たなかった。 */
        default void fgNo() {
        }

        /** PC の画面の画像が来た（署名を確かめた後）。 */
        default void frame(Screen.Frame f) {
        }

        /** tap の訳（ok・old・out・moved・fail）。 */
        default void tapped(long id, String code) {
        }

        /**
         * 画像 fid に入った入力。
         * seq＝その入力の行の番号・waitMs＝PC が打ってから撮り始めるまで・pcMs＝撮り始めてから送るまで・sentNanos＝スマホがその行を書いた時刻
         * （System.nanoTime・分からなければ -1）。
         */
        default void lat(long fid, long seq, int waitMs, int pcMs, long sentNanos) {
        }

        /** 画像 k.fid を描く時の仕上げの穴（署名を確かめた後・形の正しい物だけ・その画像の頭の行の前に来る）。 */
        default void keep(Screen.Keep k) {
        }

        /** 画像 r.fid は全体の一部だけを切った画像（署名を確かめた後・その画像の頭の行の前に来る）。 */
        default void roi(Screen.Roi r) {
        }

        /** PC の画像が動いている（画像 fid の前・動いている間は 1 秒に 1 回）。 */
        default void moved(long fid) {
        }

        /** PC の音の 1 行（頭の形を確かめ・中身の sha256 を含めた印を確かめた後）。 */
        default void aframe(Audio.Frame f) {
        }

        /** PC の音が鳴り終わった（pos＝送った最後のサンプルの次・署名を確かめた後）。 */
        default void aend(long seq, long pos) {
        }

        /** サーバーの撮り手の様子（on＋形・off・err＋訳・署名を確かめた後・形の正しい物だけ）。 */
        default void astate(String word, String value) {
        }
    }

    // 書いた行の番号 → 書いた時刻（System.nanoTime）。新しい方から 256 行
    private final long[] sentSeq = new long[256], sentAt = new long[256];

    private void noteSent(long seq) {
        wroteSeq = seq;
        int i = (int) (seq & 255);
        synchronized (sentSeq) {
            sentSeq[i] = seq;
            sentAt[i] = System.nanoTime();
        }
    }

    /** 行 seq を書いた時刻（System.nanoTime）。覚えていなければ -1。 */
    public long sentAt(long seq) {
        int i = (int) (seq & 255);
        synchronized (sentSeq) {
            return sentSeq[i] == seq ? sentAt[i] : -1;
        }
    }

    public interface Clock {
        long now();
    }

    private static final Pattern NONCE = Pattern.compile("[0-9a-f]{32}");
    /** 読み手が終わった＝書き手を起こす印（列に入れるだけ・行にしない）。 */
    private static final Object WAKE = new Object();
    /** 列の中の動きの入れ物（まだ書いていない間だけ後ろから足す）。 */
    private static final class Moves {
        int dx, dy;
        int wv, wh;   // 1.5: 細かいホイール（1/120 段）も同じ入れ物で足し合わせる＝詰まっても行が溜まらない
    }

    // 通知の受信の接続は画面のオン・オフで間隔を替える（NoteWatch.asleep）＝動いている間に書き換えるので volatile
    public volatile long pingMs = 1500;
    public volatile long retryMs = 1000;
    public volatile int readTimeoutMs = 5000;
    /**
     * つなぎ損ねが続いたら待つ間を倍々に延ばす上限（0＝延ばさない＝今まで通り retryMs ごと）。
     * 通知の受信の接続だけが使う（PC が止まっている間、15 秒ごとに全部の住所を叩き続けていた）。延ばした待ちは poke() で切り上げる。
     */
    public volatile long retryMaxMs = 0;
    /** 接続して最初に送る行（既定は ping）。通知の監視は「notify 1」＝サーバーが監視専用として受ける（start の前に決める）。 */
    public String firstLine = "ping";

    private volatile boolean noteOk;   // サーバーが notify を受ける（caps）

    /** サーバーが通知の監視（notify）を受けると言った（今の接続の caps）。 */
    public boolean noteOk() {
        return noteOk;
    }
    /** 行に載せる時刻（壁の時計＝サーバーの時刻と比べる）。 */
    public Clock clock = new Clock() {
        public long now() {
            return System.currentTimeMillis();
        }
    };

    private final Dialer dialer;
    private final Creds creds;
    private final Listener listener;
    private final LinkedBlockingQueue<Object> q = new LinkedBlockingQueue<>();   // 命令（String）と動きの入れ物（Moves）
    private final Object moveLock = new Object();
    private Moves tail;   // 列の一番後ろにある、まだ書いていない入れ物（moveLock の中で）
    private volatile boolean running;
    private volatile State state = State.DOWN;
    private volatile Socket sock;
    private volatile Thread th;
    /**
     * 読み手が知らせる（カード・画像・住所・訳）間と、stop が接続を外す間を同じ錠で。
     * stop が返った後は、その接続から読んだ行を1つも知らせない（相手の PC を替えた後に前の PC のカード・画像・住所を混ぜない）。
     * 知らせの中で長く待つ物（二進を読む等）は錠の外。stop は Link の錠 → この錠の順で取る（知らせの中から start・stop は呼ばない）。
     */
    private final Object deliver = new Object();

    public Link(String host, int port, Creds creds, Listener listener) {
        this(plain(host, port), creds, listener);
    }

    public Link(Dialer dialer, Creds creds, Listener listener) {
        this.dialer = dialer;
        this.creds = creds;
        this.listener = listener;
    }

    /** この thread がまだ今の物か（stop→start が速くても古い thread は抜ける）。 */
    private boolean alive() {
        return running && th == Thread.currentThread();
    }

    public State state() {
        return state;
    }

    private void set(State s) {
        boolean changed;
        synchronized (this) {   // 読み手と書き手が同時に呼んでも、知らせの順と最後の値をそろえる
            changed = state != s;
            state = s;
            if (changed) listener.state(s);
        }
    }

    /** 読み手から: その接続がまだ今の物の時だけ（stop の後に前の接続の「ok」で UP にしない）。stop と同じ Link の錠の中で確かめる。 */
    private void setIf(Thread owner, State s) {
        synchronized (this) {
            if (th != owner) return;
            set(s);
        }
    }

    public synchronized void start() {
        if (running) return;
        running = true;
        state = State.DOWN;
        th = new Thread(new Runnable() {
            public void run() {
                loop();
            }
        }, "remote-link");
        th.setDaemon(true);
        th.start();
    }

    /** 止める（サーバーは切れたら押している物を全部離す）。 */
    public synchronized void stop() {
        running = false;
        Thread t;
        synchronized (deliver) {   // 知らせの途中ならその1つが終わるのを待つ＝この後は前の接続の行を知らせない
            t = th;
            th = null;
        }
        final Socket old = sock;   // 今の socket を先に取る（すぐ start した時の新しい socket を閉じない）
        if (old != null) {
            new Thread(new Runnable() {   // TLS の close は書き手を待つことがある＝呼んだ thread（画面）を止めない
                public void run() {
                    try {
                        old.close();
                    } catch (IOException ignored) {
                    }
                }
            }, "remote-close").start();
        }
        if (t != null) t.interrupt();
        clearQueue();
        state = State.DOWN;   // 次に start した時に古い UP を見せない（知らせはしない）
    }

    /** 命令を送る（つながっていない時は捨てて false）。この後の動きは新しい入れ物へ＝命令の後ろに並ぶ。 */
    public boolean send(String cmd) {
        if (state != State.UP || cmd == null || cmd.isEmpty()) return false;
        synchronized (moveLock) {
            tail = null;
            return q.offer(cmd);
        }
    }

    /** 動きは列の一番後ろの入れ物へ足す（後ろが命令なら新しい入れ物を積む）＝前の命令を追い越さない。 */
    public void move(int dx, int dy) {
        if (state != State.UP) return;
        synchronized (moveLock) {
            if (tail == null || tail.wv != 0 || tail.wh != 0) {   // スクロールの入った入れ物には足さない＝「動く→スクロール→動く」の順を保つ
                tail = new Moves();
                q.offer(tail);
            }
            tail.dx += dx;
            tail.dy += dy;
        }
    }

    /** 細かいホイール（1/120 段・サーバーが caps wheelf を言った時だけ呼ぶ）。動きと同じ入れ物に足す＝前の命令を追い越さない。 */
    public void wheelFine(int v, int h) {
        if (state != State.UP) return;
        synchronized (moveLock) {
            if (tail == null || tail.dx != 0 || tail.dy != 0) {   // 動きの入った入れ物には足さない（スクロールは動きの後ろに並ぶ）
                tail = new Moves();
                q.offer(tail);
            }
            tail.wv += v;
            tail.wh += h;
        }
    }

    /** 入れ物を取り出して行にする（2000・2400 を超える分は何行かに分ける）。 */
    private java.util.List<String> take(Moves m) {
        int x, y, v, h;
        synchronized (moveLock) {
            if (tail == m) tail = null;   // 書き始めた入れ物には足さない
            x = m.dx;
            y = m.dy;
            v = m.wv;
            h = m.wh;
        }
        java.util.List<String> out = new java.util.ArrayList<>();
        while (x != 0 || y != 0) {
            int sx = Math.max(-2000, Math.min(2000, x)), sy = Math.max(-2000, Math.min(2000, y));
            out.add("move " + sx + " " + sy);
            x -= sx;
            y -= sy;
        }
        while (v != 0) {
            int s = Math.max(-2400, Math.min(2400, v));
            out.add("wheelf " + s);
            v -= s;
        }
        while (h != 0) {
            int s = Math.max(-2400, Math.min(2400, h));
            out.add("hwheelf " + s);
            h -= s;
        }
        return out;
    }

    /** 試験用: 列の中身を行にして空にする。 */
    public java.util.List<String> drainForTest() {
        java.util.List<String> out = new java.util.ArrayList<>();
        Object o;
        while ((o = q.poll()) != null) {
            if (o instanceof Moves) out.addAll(take((Moves) o));
            else if (o instanceof String) out.add((String) o);   // 起こす印（WAKE）は行にしない
        }
        return out;
    }

    /** 試験用: つながったことにする。 */
    public void upForTest() {
        state = State.UP;
    }

    private void clearQueue() {
        synchronized (moveLock) {
            q.clear();
            tail = null;
        }
    }

    private void closeSock() {
        Socket s = sock;
        if (s != null) {
            try {
                s.close();
            } catch (IOException ignored) {
            }
        }
    }

    private void loop() {
        final Thread me = Thread.currentThread();   // 状態は「まだ今の thread か」を Link の錠の中で確かめて（setIf）
        while (alive()) {
            String dev = creds.dev();
            byte[] key = creds.key();
            if (dev == null || key == null) {
                setIf(me, State.NOKEY);
                nap(retryMs);
                continue;
            }
            boolean[] reached = {false, false};   // {合言葉まで届いた, UP になった}
            boolean badPin = false;
            long began = System.nanoTime();
            try {
                session(dev, key, reached);
            } catch (IOException | RuntimeException e) {
                badPin = Tls.isPinMismatch(e);   // 下で決める
                lastErr = e.getClass().getSimpleName() + (e.getMessage() == null ? "" : ": " + e.getMessage());
            }
            if (!alive()) break;
            clearQueue();
            if (!reached[1]) misses++;   // UP にならずに終えた（Router が網の道の候補の一巡を数える）
            if (badPin) setIf(me, State.BADPIN);
            // 届かなかった（サーバーが止まっている・USB が抜けている）なら、前の NOKEY・BADKEY を残さず DOWN
            else if (!reached[0] || state == State.UP) setIf(me, State.DOWN);
            boolean bad = state == State.BADKEY || state == State.BADTIME || state == State.BADPIN;
            // UP で retryMs より長く続いた接続が切れた（網が替わった・サーバーが起こし直した）＝1 回目は寝ずにつなぎ直す
            //（短い接続の後・つなぎ損ねの後は今まで通り寝る＝詰めて回らない）
            if (!bad && reached[1] && System.nanoTime() - began >= retryMs * 1000000L) {
                fails = 0;   // 長く続いた接続＝待ちの延ばしを戻す
                continue;
            }
            // 届かなかった（合言葉の前）＝その住所の訳。まだ試していない別の住所があればすぐ次へ（一巡したら今まで通り寝る）
            if (!bad && !reached[0] && another()) {
                nap(NEXT_ADDR_MS);
                continue;
            }
            fails++;   // 住所を一巡してつなげなかった・すぐ切れた・断られた
            napLong(backoff(bad ? Math.max(retryMs, 3000) : retryMs, retryMaxMs, fails));
        }
    }

    private volatile int misses;
    private volatile int fails;   // 続けてつなぎ損ねた回数（延ばしの段・長く続いた接続で 0）
    private volatile int pings;   // 送った ping の数（始めからの合計・電池の測り）
    private final Object napLock = new Object();
    private boolean poked;   // napLock の中

    /**
     * つなぎ損ねが fails 回続いた後に待つ間＝base を倍々（max 以下・max が base 以下なら base のまま＝延ばさない）。
     * 例 base 15 秒・max 10 分＝15・30・60・120・240・480・600・600…
     */
    public static long backoff(long base, long max, int fails) {
        if (max <= base || fails <= 1) return base;
        long w = base;
        for (int i = 1; i < fails && w < max; i++) w *= 2;
        return Math.min(w, max);
    }

    /** 送った ping の数（始めからの合計）。 */
    public int pings() {
        return pings;
    }

    /**
     * 延ばしている待ちを切り上げて今すぐつなぎ直す・つながっていれば書き手を起こす（間隔を替えた時に今の pingMs で測り直す）。
     * 画面が点いた・網が替わった時に呼ぶ。止めている Link には何もしない。
     */
    public void poke() {
        if (!running) return;
        synchronized (napLock) {
            poked = true;
            napLock.notifyAll();
        }
        fails = 0;
        q.offer(WAKE);
    }

    /** poke() で起こせる眠り（stop は今まで通り interrupt で起こす）。 */
    private void napLong(long ms) {
        long end = System.nanoTime() + ms * 1000000L;
        synchronized (napLock) {
            poked = false;
            try {
                long left;
                while (!poked && running && (left = (end - System.nanoTime()) / 1000000L) > 0) napLock.wait(left);
            } catch (InterruptedException ignored) {
            }
            poked = false;
        }
    }

    private boolean another() {
        try {
            return dialer.another();
        } catch (RuntimeException e) {
            return false;
        }
    }

    /** UP にならずに終えたつなぎの数（始めからの合計・増えた数だけ見る）。 */
    public int misses() {
        return misses;
    }

    /**
     * 上の道の試し＝つないで TLS を握り（Dialer.secure）、サーバーの合言葉の1行（nonce）まで読めたら届いた
     * （session と同じ道・鍵は確かめない・何も送らずに閉じる）。前は TCP の connect だけ＝adb reverse だけ残ってサーバーが止まっている・
     * 証明書の値が違う相手でも「届いた」になり、上がって FAIL_MS 止まっていた。connectMs＝つなぐまで・readMs＝合言葉を読むまで。
     */
    public static boolean reach(Dialer d, int connectMs, int readMs) {
        Socket raw = null, s = null;
        try {
            SocketAddress to = d.where();
            if (to == null) return false;
            raw = d.raw();
            raw.connect(to, connectMs);
            s = d.secure(raw);
            s.setSoTimeout(readMs);
            String first = new LineIn(s.getInputStream()).readLine();
            return first != null && first.startsWith("nonce ") && NONCE.matcher(first.substring(6).trim()).matches();
        } catch (IOException | RuntimeException e) {
            return false;
        } finally {
            for (Socket x : new Socket[]{s, raw}) {
                if (x == null) continue;
                try {
                    x.close();
                } catch (IOException ignored) {
                }
            }
        }
    }

    private void session(String dev, byte[] key, boolean[] reached) throws IOException {
        SocketAddress to = dialer.where();
        if (to == null) throw new IOException("no route");
        Socket pre = dialer.raced(to, 2000);   // 網の候補を並べて叩いた（先に届いた候補・null＝並べない）
        Socket raw = pre != null ? pre : dialer.raw();
        sock = raw;
        Socket s = raw;
        try {
            if (!alive()) throw new IOException("stopped");
            if (pre == null) raw.connect(to, 2000);
            raw.setTcpNoDelay(true);
            s = dialer.secure(raw);
            sock = s;
            if (!alive()) throw new IOException("stopped");
            talk(s, dev, key, reached);
        } finally {
            try {
                s.close();
            } catch (IOException ignored) {
            }
            try {
                raw.close();
            } catch (IOException ignored) {
            }
            if (sock == s || sock == raw) sock = null;
        }
    }

    private void talk(final Socket s, String dev, final byte[] key, final boolean[] reached) throws IOException {
        int soTo = readTimeoutMs;
        s.setSoTimeout(soTo);
        final LineIn in = new LineIn(s.getInputStream());   // 行の後の二進（動画の1枚）も読む
        String first = in.readLine();
        if (first == null || !first.startsWith("nonce ")) throw new IOException("no nonce");
        final String nonce = first.substring(6).trim();
        if (!NONCE.matcher(nonce).matches()) throw new IOException("bad nonce");
        reached[0] = true;
        lastErr = null;   // 届いた＝前のつなぎ損ねの訳を次の失敗に持ち越さない
        fine = false;   // 新しい接続は caps を聞くまで段で送る
        mods = paste = shiftOk = choicesOk = screenOk = h264Ok = netOk = stillOk = bigOk = keepOk = slowStillOk = roiOk = nlOk = ecoOk = gestOk = false;   // ecoOk も・keepOk も・slowStillOk も・roiOk・nlOk も
        usage2Ok = false;
        cmAnyOk = term2Ok = false;   // 新しい接続は caps を聞くまで言わない
        cliSayOk = cliSay2Ok = cliSayNlOk = cliSayNl2Ok = cliStopOk = cliAllSelOk = false;   // 新しい接続は caps を聞くまで言わない（clisay2 も・clistop も）
        cliQOk = false;   // cliq（同じ）
        cliQbOk = cmPermOk = false;   // cliqb・cmperm（同じ）
        cliDlgOk = false;   // clidlg（同じ）
        srvQOk = false;   // サーバーの預かり（srvq・同じ）
        xfwdOk = false;   // 会話の転送（xfwd・同じ）
        sugOk = sugWhyOk = false;   // 入力欄の上の候補（sug・同じ）・候補が出ない訳（sugw・同じ）
        objsOk = objFileOk = slash2Ok = agyBoostOk = slash3Ok = cliNew3Ok = false;   // サーバーの objs・以前の objfile・以前の slash2・以前の agyboost・サーバーの slash3・サーバーの clinew3
        previewOk = false;   // プレビュー（caps preview・同じ）
        permMarkOk = false;   // caps permmark（同じ）
        smetaOk = false;   // サーバーの smeta（新しい接続は caps を聞くまで言わない）
        projOk = false;    // サーバーの proj（同じ）
        projoOk = false;   // サーバーの projo（同じ）
        projPinOk = false; // サーバーの projpin（同じ）
        archOk = false;    // サーバーの arch（同じ）
        cliAcpOk = false;  // サーバーの cliacp（同じ）
        cliCapOk = false;  // サーバーの clicap（同じ）
        cliMkdirOk = false;   // サーバーの climkdir（同じ）
        cmoreOk = false;   // サーバーの cmore（同じ）
        topenOk = false;   // サーバーの topen（同じ）
        kaOk = false;      // サーバーの keepalive（同じ）
        aliasOk = false;   // サーバーの alias（同じ）
        cbqOk = presOk = false;   // サーバーの cbq・presence（同じ）
        sideOk = false;    // サーバーの side（同じ）
        ctxuOk = false;    // サーバーの ctxu（同じ）
        noteOk = false;
        agentsReadOnly = false;
        convOk = convSayOk = agentsOk = filesOk = afilesOk = slashOk = modelOk = usageOk = nativeOk = nsayOk = cxnoteOk = cxmodelOk = cliOk = cliAgyOk = cliAuthOk = cliAuth2Ok = vouchOk = vouchAdmOk = cliOptsOk = cliNew2Ok = false;   // cliOptsOk・cliNew2Ok
        fgOk = fgOn = false;   // 新しい接続は fg の行を聞くまで Claude でない扱い
        wroteSeq = ackSeq = 0;   // 新しい接続は番号を 1 から数え直す
        audioOk = capsSeen = fbOk = replyOk = sayBackOk = zoomLinkOk = seenOk = matesOk = hintOk = false;   // fbOk も・replyOk も・sayBackOk も・zoomLinkOk も・seenOk も・matesOk も
        peers = 0;   // 新しい接続は peers を聞くまで 0（パッドの2本指はスクロールのまま）
        monsOk = false;   // 新しい接続は caps を聞くまで full:N を言わない・並びは聞くまで 1 枚
        mons = Screen.NO_MONS;
        conns++;       // つなぎ直した＝PC は Ctrl を離している
        OutputStream out = s.getOutputStream();
        clearQueue();
        final Thread owner = Thread.currentThread();
        Thread reader = new Thread(new Runnable() {
            public void run() {
                read(in, s, key, nonce, owner, reached);
            }
        }, "remote-read");
        reader.setDaemon(true);
        reader.start();
        long seq = 0;
        long last = 0;
        Object item = firstLine;   // 最初の1行で鍵を確かめる（印の合う "ok" で UP）・監視は notify 1（画面の接続を蹴らない専用の接続）
        while (alive() && !s.isClosed()) {
            if (item instanceof Moves) {
                for (String line : take((Moves) item)) {
                    write(out, Proto.line(key, nonce, dev, ++seq, clock.now(), line));
                    noteSent(seq);
                    last = System.nanoTime();
                }
            } else if (item instanceof String) {
                write(out, Proto.line(key, nonce, dev, ++seq, clock.now(), (String) item));
                noteSent(seq);
                last = System.nanoTime();
            } else if (System.nanoTime() - last >= pingMs * 1000000L) {   // 何も来なかった・起こす印（WAKE）
                write(out, Proto.line(key, nonce, dev, ++seq, clock.now(), "ping"));
                last = System.nanoTime();
                pings++;
            }
            if (readTimeoutMs != soTo) s.setSoTimeout(soTo = readTimeoutMs);   // 間隔を替えた（次の読みから効く）
            // 次の ping まで寝る（前は 20ms ごとに起きていた＝毎秒 50 回）。stop は socket を閉じる→読み手が終わって WAKE で起こす・
            // 読み手が終わった（切れた）時も WAKE で起こす＝切れたのに気づくのは今まで通りすぐ
            long wait = pingMs - (System.nanoTime() - last) / 1000000L;
            try {
                item = q.poll(Math.max(1, wait), TimeUnit.MILLISECONDS);
            } catch (InterruptedException e) {
                return;
            }
        }
    }

    private static void write(OutputStream out, String line) throws IOException {
        out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }

    private volatile boolean fine, mods, paste, shiftOk, choicesOk, screenOk, h264Ok, netOk, stillOk, bigOk, keepOk, slowStillOk, roiOk, nlOk, ecoOk, gestOk;
    private volatile boolean audioOk, capsSeen;
    private volatile boolean fbOk;
    private volatile boolean replyOk;
    private volatile boolean sayBackOk;
    private volatile boolean zoomLinkOk;
    private volatile boolean seenOk;
    private volatile boolean matesOk;
    private volatile boolean monsOk;
    private volatile Screen.Mons mons = Screen.NO_MONS;   // 今の接続の PC の画面の並び
    private volatile boolean hintOk;
    private volatile boolean convOk;
    private volatile boolean convSayOk;
    private volatile boolean agentsOk;
    private volatile boolean agentsReadOnly;
    private volatile boolean filesOk;
    private volatile boolean afilesOk;
    private volatile boolean slashOk;
    private volatile boolean modelOk, usageOk, usage2Ok;
    private volatile boolean cmAnyOk;   // 会話ごとの替え方（cmt）と cmset2（CLI の会話・サーバーが起こした CLI の会話でも替える）
    private volatile boolean term2Ok;   // ターミナル（tnew・tin・tsize・tclose）＝この端末が PC の admin の時だけサーバーが言う
    private volatile boolean cliSayOk, cliSay2Ok, cliSayNlOk, cliSayNl2Ok, cliStopOk, cliAllSelOk;  // CLI の会話へ文字を送る（clisay）・一覧に出す CLI の会話の日数を選ぶ（cliallsel）
    private volatile boolean cliQbOk;   // サーバーが起こした裏の会話（印 b・claude --bg）が考え中でも送ってよい（Claude Code が預かって作業の区切りで読む＝csaid later）
    private volatile boolean cliDlgOk;   // PC で開いている画面（ダイアログ）を閉じて預かりの文を送る（clidlg <lid> close・clisay と一緒の時だけ）
    private volatile boolean cmPermOk;   // 会話の途中で権限（毎回聞く・自動・計画）も替える（cmp・cmperm・cmany と一緒の時だけ）
    private volatile boolean cliQOk;   // 考え中の CLI の会話（印 l）へも送ってよい（サーバーが今の番へ差し込むか、番の終わりまで預かる）
    private volatile boolean xfwdOk;   // 会話の転送（cfwd・cfwdd）
    private volatile boolean sugOk;    // 入力欄の上の候補（sugv 1|0 を言い、cli sug の行を受ける）
    private volatile boolean sugWhyOk; // 候補が出ない訳（sugv 2 を言い、cli sgw の行を受ける）
    private volatile boolean srvQOk;   // サーバーの預かり（srvq 1・q・qn・qed・qdel・qnow）＝作業中の会話へ送った文をサーバーが預かって区切りで送る
    private volatile boolean smetaOk;            // 会話ごとの作業フォルダ・作った時刻・枝（smeta 1・sm の行）
    private volatile boolean projoOk;            // プロジェクトの群の手での並べ替え（proj <n> order …）
    private volatile boolean projPinOk;          // ピン留めの群（proj <n> pin|unpin …）
    private volatile boolean projOk;             // 手で分けるプロジェクト（proj 1・projs・pj・pjx・pa・projd の行）
    private volatile boolean archOk;             // 会話のアーカイブ（arch 1・archs・ar・arx・projd の行）
    private volatile boolean cmoreOk;             // 会話の前の方を読む（cmore・cbo・cme）
    private volatile boolean topenOk;             // サーバー（caps topen）: 会話を PC の画面のターミナルのウィンドウで開く（topen・topened）
    private volatile boolean cbqOk, presOk;       // 作業中に送った発言の印（cbq）・会話ごとのオンライン・オフライン（presence・pres の行）
    private volatile boolean aliasOk;             // 会話の呼び名（alias <lid> <b64|->・aliasd の行・カードに呼び名）
    private volatile boolean kaOk;                // 裏の会話の「自動で再起動」（keepalive <lid> on|off・kad の行）
    private volatile boolean ctxuOk;              // ctx の行の広い形（side 2・「ctx <番号> <使った|-> <ウィンドウ|-> <x|e|->」）
    private volatile boolean sideOk;              // 会話のサイドバーの行（side 1・ctx・todo・term）
    private volatile boolean objsOk, objFileOk, slash2Ok, agyBoostOk;   // 物の塊（sessions 11・co・oget）・SendUserFile の汎用ファイル（objfile）・CLI の会話にも「/」の一覧・Antigravity のオーケストラ（/boost・/swarm）
    private volatile boolean previewOk;   // プレビュー（caps preview）
    private volatile boolean slash3Ok;   // Codex のアプリの会話にも「/」の一覧
    private volatile boolean cliNew3Ok;   // 新しい会話の画面の「/」（slash new:<種類>）と 📎
    private volatile boolean permMarkOk;  // サーバー caps permmark: 許可の答えに見せた問いの字の印を付けてよい
    private volatile boolean cliMkdirOk;  // 新しい会話の作業フォルダを PC に作る（cli mkdir・cli mkdird）
    private volatile boolean nativeOk;            // Codex 等の会話も一覧に（sessions 4・6 つ目の欄・印 o）
    private volatile boolean nsayOk;              // Codex の会話へ送れる（sessions 5・送れる会話は印 o が無い）
    private volatile boolean cxnoteOk;            // 取り消した知らせ（sessions 6・cb の種類 n）
    private volatile boolean cxmodelOk;           // Codex の会話にも cm（読むだけのモデル・強さ）
    private volatile boolean cliOk;               // CLI の会話（cli の行・sessions 7・印 l）

    /** サーバーが CLI の会話を受けると言った（caps に clilive）。 */
    public boolean cliOk() {
        return cliOk;
    }

    private volatile boolean cliAgyOk;            // Antigravity CLI（sessions 8・種類 gcli）

    /** サーバーが Antigravity CLI も出せると言った（caps に cliagy）。 */
    public boolean cliAgyOk() {
        return cliAgyOk;
    }

    private volatile boolean cliAcpOk;            // サーバーの表の種類の CLI の会話（cliacp 1・cli kinds）

    /** サーバーが表の種類の CLI の会話も出せると言った（caps に cliacp）。 */
    public boolean cliAcpOk() {
        return cliAcpOk;
    }

    private volatile boolean cliCapOk;            // サーバーの種類ごとの表（clicap 1・cap の行）

    /** サーバーが AI の種類ごとの「できる事の表」（cap の行）を出せると言った（caps に clicap）。 */
    public boolean cliCapOk() {
        return cliCapOk;
    }

    private volatile boolean cliAuthOk;           // ログイン無しの CLI を知らせられる（sessions 9）

    /** サーバーが「入っているがログインしていない CLI」を知らせると言った（caps に cliauth）。 */
    public boolean cliAuthOk() {
        return cliAuthOk;
    }

    private volatile boolean cliAuth2Ok;          // ログイン切れの CLI を 3/~ で知らせる（sessions 10）
    private volatile boolean vouchOk;             // 他端末一括連携の保証（vouch / vouchok）を受ける
    private volatile boolean vouchAdmOk;          // このスマホは PC から見て admin（caps に vouchadm・無ければ vouch を送らない）

    private volatile boolean cliOptsOk, cliNew2Ok;   // 新しい会話の選択肢の表（cli opts）・選んで始める（cli new2）

    /** サーバーが新しい会話の選択肢の表（cli opts）を答えると言った（caps に cliopts）。 */
    public boolean cliOptsOk() {
        return cliOptsOk;
    }

    /** サーバーが cli new2（モデル・強さ・権限を選んで始める）を受けると言った（caps に clinew2）。 */
    public boolean cliNew2Ok() {
        return cliNew2Ok;
    }

    /** サーバーがログイン切れの CLI（3/~）を知らせると言った（caps に cliauth2）。 */
    public boolean cliAuth2Ok() {
        return cliAuth2Ok;
    }

    /** サーバーが他端末一括連携の保証（vouch / vouchok）を受けると言った（caps に vouch）。 */
    public boolean vouchOk() {
        return vouchOk;
    }

    /** PC がこのスマホを admin と言った（caps に vouchadm）。印は案内だけ＝出す側（PC）の admin 判定は別に効く。 */
    public boolean vouchAdmOk() {
        return vouchAdmOk;
    }
    private volatile boolean fgOk, fgOn;

    /** 今の接続のサーバーが前のウィンドウの様子（fg の行）を送るか（caps に fg）。 */
    public boolean fgOk() {
        return fgOk;
    }

    /** 今の接続のサーバーが最後に言った「前のウィンドウが Claude のアプリか」（言うまでは偽）。 */
    public boolean claudeFront() {
        return fgOk && fgOn;
    }

    /** 今の接続のサーバーが見ている会話のモデル・エフォート（cm）を送り、cmset を受けるか（caps に model）。 */
    public boolean modelOk() {
        return modelOk;
    }

    /** 今の接続のサーバーが会話ごとの替え方（cmt）を送り、cmset2 を受けるか（caps に cmany・model と一緒の時だけ）。 */
    public boolean cmAnyOk() {
        return cmAnyOk;
    }

    /** 今の接続のサーバーがターミナル（tnew 等）を受けるか（caps に term2）。 */
    public boolean term2Ok() {
        return term2Ok;
    }

    /** 今の接続のサーバーが使用量（usage）を答えるか（caps に usage）。 */
    public boolean usageOk() {
        return usageOk;
    }

    public boolean usage2Ok() {
        return usage2Ok;
    }

    /** サーバーが物の塊（co の行・oget の命令・sessions 11）を受けると言った（caps に objs）。 */
    public boolean objsOk() {
        return objsOk;
    }

    /** サーバーが SendUserFile の汎用ファイル（種類 f・objfile 1）を受けると言った（caps に objfile・objs と一緒の時だけ）。 */
    public boolean objFileOk() {
        return objFileOk;
    }

    /** サーバーがプレビュー（種類 w・preview 1）を受けると言った（caps に preview・objs と一緒の時だけ）。 */
    public boolean previewOk() {
        return previewOk;
    }

    /** CLI の会話へ文字を送れる（caps に clisay）。 */
    public boolean cliSayOk() {
        return cliSayOk;
    }

    /** 印 b の CLI の会話にも 📎（添付の行）と「/」（一覧にある名前）を送れる（caps に clisay2・clisay と一緒に言うサーバーだけ）。 */
    public boolean cliSay2Ok() {
        return cliSay2Ok;
    }

    /** CLI の会話へ送る文の改行を、サーバーが空白につないで 1 行で打つ（caps に clisaynl・clisay と一緒に言うサーバーだけ）。 */
    public boolean cliSayNlOk() {
        return cliSayNlOk;
    }

    /** 改行を保ったまま貼り付けの中で打つ＝各行の頭の / @ ! # の止めは 1 行目だけ（caps に clisaynl2・clisaynl と一緒に言うサーバーだけ）。 */
    public boolean cliSayNl2Ok() {
        return cliSayNl2Ok;
    }

    /** 印 b の CLI の会話（裏の会話）も「cli stop」で止められる（caps に clistop・clisay と一緒に言うサーバーだけ）。 */
    public boolean cliStopOk() {
        return cliStopOk;
    }

    /** 考え中の CLI の会話（印 l）へも送ってよい（caps に cliq）。 */
    public boolean cliQOk() {
        return cliQOk;
    }

    /** 裏の会話（印 b）が考え中でも送ってよい（caps に cliqb・clisay と一緒に言うサーバーだけ）。 */
    public boolean cliQbOk() {
        return cliQbOk;
    }

    /** 「閉じて送る」（clidlg）を受ける（caps に clidlg・clisay と一緒に言うサーバーだけ）。 */
    public boolean cliDlgOk() {
        return cliDlgOk;
    }

    /** 会話の途中で権限も替える（caps に cmperm・model と cmany と一緒に言うサーバーだけ）。 */
    public boolean cmPermOk() {
        return cmPermOk;
    }

    /** サーバーが会話の転送（cfwd を受け cfwdd を返す）を受けると言った（caps に xfwd・会話のパネルと一緒の時だけ）。 */
    public boolean xfwdOk() {
        return xfwdOk;
    }

    /** サーバーが入力欄の上の候補（sugv を受け、cli sug を返す）を出すと言った（caps に sug・会話のパネルと一緒の時だけ）。 */
    public boolean sugOk() {
        return sugOk;
    }

    /** サーバーが、候補が出ない訳（sugv 2 を受け、cli sgw を返す）を出すと言った（caps に sugw・sug と一緒の時だけ）。 */
    public boolean sugWhyOk() {
        return sugWhyOk;
    }

    /** サーバーの預かり（caps に srvq）: srvq 1 を言えば、作業中の会話へ送った文をサーバーが預かり、q・qn の行で今の預かりを送ってくる。 */
    public boolean srvQOk() {
        return srvQOk;
    }

    /** 一覧に出す CLI の会話の日数を接続ごとに選べる（caps に cliallsel）。 */
    public boolean cliAllSelOk() {
        return cliAllSelOk;
    }

    /** サーバーが会話ごとの作業フォルダ・作った時刻・枝（smeta 1 を受け、sm の行を送る）と言った（caps に smeta）。 */
    public boolean smetaOk() {
        return smetaOk;
    }

    /** サーバーが手で分けるプロジェクト（proj 1 を受け、projs・pj・pjx・pa・projd を送る）と言った（caps に proj・conv と一緒）。 */
    public boolean projOk() {
        return projOk;
    }

    /** サーバーがプロジェクトの群の手での並べ替え（proj <n> order <版> <id,…>）を受けると言った（caps に projo・proj と一緒）。 */
    public boolean projoOk() {
        return projoOk;
    }

    /** サーバーがピン留めの群（proj <n> pin|unpin <lid>）を受けると言った（caps に projpin・proj と一緒）。 */
    public boolean projPinOk() {
        return projPinOk;
    }

    /** サーバーが会話のアーカイブ（arch 1 を受け、archs・ar・arx・projd を送る）と言った（caps に arch・conv と一緒）。 */
    public boolean archOk() {
        return archOk;
    }

    /** サーバーが会話の前の方を読む（cmore を受け、cbo・cme を送る）と言った（caps に cmore・conv と一緒）。 */
    public boolean cmoreOk() {
        return cmoreOk;
    }

    /** サーバー: サーバーが会話を PC の画面のターミナルのウィンドウで開ける（topen を受け、topened を送る）と言った（caps に topen・conv と一緒）。 */
    public boolean topenOk() {
        return topenOk;
    }

    /** サーバーが裏の会話の「自動で再起動」を受ける（caps に keepalive・会話のパネルと一緒）。 */
    public boolean kaOk() {   // keepOk は以前の別の語（caps keep）
        return kaOk;
    }

    /** サーバーが会話の呼び名（alias を受け、aliasd を送る・カードに呼び名を添える）と言った（caps に alias・会話のパネルと一緒）。 */
    public boolean aliasOk() {
        return aliasOk;
    }

    /** サーバーが「cbq 1」を受け、作業中に送った発言の印（cbq の行）を送ると言った（caps に cbq・会話のパネルと一緒）。 */
    public boolean cbqOk() {
        return cbqOk;
    }

    /** サーバーが「presence 1」を受け、会話ごとのオンライン・オフライン（pres の行）を送ると言った（caps に presence・会話のパネルと一緒）。 */
    public boolean presOk() {
        return presOk;
    }

    /** サーバーが会話のサイドバーの行（side 1 を受け、ctx・todo・term を送る）と言った（caps に side・conv と一緒）。 */
    public boolean sideOk() {
        return sideOk;
    }

    /** サーバーが ctx の行の広い形（side 2）を送ると言った（caps に ctxu・side と一緒）。 */
    public boolean ctxuOk() {
        return ctxuOk;
    }

    /** サーバーが CLI の会話にも「/」の一覧を返すと言った（caps に slash2）。 */
    public boolean slash2Ok() {
        return slash2Ok;
    }

    /** サーバーが Codex のアプリの会話（送れるカード）にも「/」の一覧を返すと言った（caps に slash3）。 */
    public boolean slash3Ok() {
        return slash3Ok;
    }

    /** サーバーが新しい会話の画面の「/」の一覧（slash new:<種類>）を返し、最初の文の「添付: 」の行も受けると言った（caps に clinew3）。 */
    public boolean cliNew3Ok() {
        return cliNew3Ok;
    }

    /** サーバー caps permmark: 「cli perm …」の最後の印 m:<16桁> を受ける（今の問いと違えば答えず changed）。 */
    public boolean permMarkOk() {
        return permMarkOk;
    }

    /** サーバーが新しい会話の作業フォルダを作る命令（cli mkdir）を受けると言った（caps に climkdir）。 */
    public boolean cliMkdirOk() {
        return cliMkdirOk;
    }

    /** サーバーが Antigravity CLI の新しい会話のオーケストラ（最初の文の頭の /boost・/swarm）を受けると言った（caps に agyboost）。 */
    public boolean agyBoostOk() {
        return agyBoostOk;
    }

    /** サーバーが Codex 等の会話も一覧に並べると言った（caps に native・sessions 4）。 */
    public boolean nativeOk() {
        return nativeOk;
    }

    /** サーバーが Codex の会話へ送れると言った（caps に nsay・sessions 5）。 */
    public boolean nsayOk() {
        return nsayOk;
    }

    /** サーバーが取り消した知らせを送ると言った（caps に cxnote・sessions 6）。 */
    public boolean cxnoteOk() {
        return cxnoteOk;
    }

    /** サーバーが Codex の会話にも cm を送ると言った（caps に cxmodel）。 */
    public boolean cxmodelOk() {
        return cxmodelOk;
    }

    /** 今の接続のサーバーが会話のパネルの「/」の一覧（slash を受け、slash の行を送る）を出すか（caps に slash）。 */
    public boolean slashOk() {
        return slashOk;
    }

    /** 今の接続のサーバーがファイル（fput・fdat・fend を受け、fsaved を送る）を受けるか（caps に files）。 */
    public boolean filesOk() {
        return filesOk;
    }

    /** エージェントの会話へもファイルを受けるか（caps に afiles・sessions 3 で一覧の印 f）。 */
    public boolean afilesOk() {
        return afilesOk;
    }

    private volatile long wroteSeq, ackSeq;   // この接続で書いた行の番号・サーバーが ok を返した一番大きい番号

    /**
     * サーバーの返事（ok）がまだ来ていない行の数＋送る列に残っている物の数（ファイルの小分けを溜めすぎない）。
     * スマホの送り溜め（TCP）に積もった分も数える＝遅い道でパッドの操作を何秒も待たせない。
     */
    public int queued() {
        long w = wroteSeq, a = ackSeq;
        return (int) Math.min(Integer.MAX_VALUE, q.size() + Math.max(0, w - a));
    }

    /** 今の接続のサーバーがエージェントの窓口（agents・anew・sessions 2 を受け、agents・anewed を送る）か（caps に agents）。 */
    public boolean agentsOk() {
        return agentsOk;
    }

    public boolean agentsReadOnly() {
        return agentsReadOnly;
    }

    /** 今の接続のサーバーが会話のパネルから打つ（csay を受け、csaid を送る）か（caps に convsay）。 */
    public boolean convSayOk() {
        return convSayOk;
    }

    /** 今の接続のサーバーが会話のパネル（sessions・watch・front を受け、sessions・conv・cb・cs・fronted を送る）か（caps に conv）。 */
    public boolean convOk() {
        return convOk;
    }

    /** 今の接続のサーバーが hint（欄が空の「送る」＝PC の灰色の候補）を受けるか（caps に hint・古いサーバーは断って切る）。 */
    public boolean hintOk() {
        return hintOk;
    }

    /** 今の接続のサーバーが mates の行（別の端末の名前と役）を送るか（caps に mates）。 */
    public boolean matesOk() {
        return matesOk;
    }

    /** 今の接続のサーバーが view の full:N を受け、mons の行を送るか（caps に mons・古いサーバーは full:N を断って切る）。 */
    public boolean monsOk() {
        return monsOk;
    }

    /** 今の接続の PC の画面の並び（mons の行を聞くまで・caps に mons の無いサーバーは 1 枚＝NO_MONS）。 */
    public Screen.Mons mons() {
        return monsOk ? mons : Screen.NO_MONS;
    }

    /** 今の接続のサーバーが seen（読むだけのカードを見た・戻す＝全部のスマホの並びから外す）を受けるか（caps に seen・古いサーバーは断って切る）。 */
    public boolean seenOk() {
        return seenOk;
    }
    private volatile int peers;                   // 同じ PC を映している別の端末の数（サーバーの peers の行）

    /** 今の接続のサーバーが zoom（パッドの2本指の拡大を映している別の端末へ渡す）を受けるか（caps に zoomlink）。 */
    public boolean zoomLinkOk() {
        return zoomLinkOk;
    }

    /** 同じ PC を映している別の端末の数（サーバーが zoomlink を言わない・まだ聞いていなければ 0）。 */
    public int peers() {
        return zoomLinkOk ? peers : 0;
    }

    /** 今の接続のサーバーが返事のカードを送り say を受けるか（caps に reply・古いサーバーは say を断って切る）。 */
    public boolean replyOk() {
        return replyOk;
    }

    /** 今の接続のサーバーが say の4つ目 b（送れた後に前の会話へ戻す）を受けるか（caps に sayback・古いサーバーは4つ目を断って切る）。 */
    public boolean sayBackOk() {
        return sayBackOk;
    }

    /** 今の接続のサーバーが「直してほしい」（fb の命令）を受けるか（caps に fb）。 */
    public boolean fbOk() {
        return fbOk;
    }

    /** 今の接続のサーバーが PC の音を送れる見込みがあるか（caps に audio＝audio の命令を受ける）。 */
    public boolean audioOk() {
        return audioOk;
    }

    /** 今の接続でサーバーの caps の行を受けたか（受けるまで「音に未対応」と決めない＝ok のすぐ後に来る）。 */
    public boolean capsSeen() {
        return capsSeen;
    }

    /** 今の接続のサーバーが省電力の印（view の e・b）を受けるか（caps に eco）。 */
    public boolean ecoOk() {
        return ecoOk;
    }

    /** 今の接続のサーバーが見ている範囲だけを撮るか（caps に roi）。 */
    public boolean roiOk() {
        return roiOk;
    }

    /** 今の接続のサーバーが key nl（改行＝Claude のウィンドウでは Shift＋Enter）を受けるか（caps に nl）。 */
    public boolean nlOk() {
        return nlOk;
    }

    /** 今の接続のサーバーが key wintab・wind を受けるか（caps に gest）。 */
    public boolean gestOk() {
        return gestOk;
    }

    /** 今の接続のサーバーが仕上げの穴（view の k と7つ目・keep の行）を受け送るか（caps に keep）。 */
    public boolean keepOk() {
        return keepOk;
    }

    /** 今の接続のサーバーがモバイル（Tailscale でスマホが Wi-Fi にいない）の仕上げを軽くするか（caps に slowstill）。 */
    public boolean slowStillOk() {
        return slowStillOk;
    }

    /** 今の接続のサーバーが view の幅を 4096 まで受けるか（caps に big＝USB の動画・拡大の時の取り直し）。 */
    public boolean bigOk() {
        return bigOk;
    }

    /** 今の接続のサーバーが仕上げの1枚（view の6つ目 s・still の行）を受け送るか（caps に still）。 */
    public boolean stillOk() {
        return stillOk;
    }

    /** 今の接続のサーバーが動画（view の v・vframe）を受けるか（caps に h264）。 */
    public boolean h264Ok() {
        return h264Ok;
    }

    /** 今の接続のサーバーが view の6つ目 w（スマホは Wi-Fi にいる）を受けるか（caps に net）。 */
    public boolean netOk() {
        return netOk;
    }

    /** 最後につなぎ損ねた訳（網の道の候補を替える時に記録へ1行）。 */
    public String lastErr() {
        return lastErr;
    }

    private volatile String lastErr;
    private volatile int conns;

    /** 今の接続のサーバーが画面を映せるか（caps に screen。古いサーバーは view・tap を断って切る）。 */
    public boolean screenOk() {
        return screenOk;
    }

    /** 今の接続のサーバーが choose を受けるか（caps に choices。古いサーバーは choose を断って切る）。 */
    public boolean choicesOk() {
        return choicesOk;
    }

    /** 何回目の接続か（つなぎ直すと増える）。 */
    public int conn() {
        return conns;
    }

    /** 今の接続のサーバーが mod shift を受けるか。 */
    public boolean shiftOk() {
        return shiftOk;
    }

    /** 今の接続のサーバーが paste を受けるか。 */
    public boolean paste() {
        return paste;
    }

    public boolean mods() {
        return mods;
    }

    /** 今の接続のサーバーが細かいホイール（wheelf・hwheelf）を受けるか（1.5）。つなぎ直すたびに false から。 */
    public boolean fine() {
        return fine;
    }

    public static java.util.List<String> capsForTest(String l) {
        return caps(l);
    }

    /** 「fg 1|0」→ 1・0（形が違えば -1）。 */
    public static int fgLine(String body) {
        return "fg 1".equals(body) ? 1 : "fg 0".equals(body) ? 0 : -1;
    }

    /** "caps wheelf x <印>" → ["wheelf", "x"]。 */
    static java.util.List<String> caps(String l) {
        String[] p = l.split(" ");
        java.util.List<String> out = new java.util.ArrayList<>();
        for (int i = 1; i < p.length - 1; i++) out.add(p[i]);
        return out;
    }

    /** サーバーの返事の印が合っているか（"ok 12 <印>"・"released <印>"）。 */
    static boolean signed(String l, byte[] key, String nonce) {
        int sp = l.lastIndexOf(' ');
        if (sp <= 0) return false;
        String body = l.substring(0, sp), mac = l.substring(sp + 1);
        return Proto.KEY_HEX.matcher(mac).matches() && java.security.MessageDigest.isEqual(
                Proto.sign(key, "S\n" + nonce, body).getBytes(StandardCharsets.US_ASCII), mac.getBytes(StandardCharsets.US_ASCII));
    }

    /** 返事を読む。owner＝この接続を開いた thread（stop→start の後の古い読み手は状態を触らない）。 */
    private void read(LineIn in, Socket s, byte[] key, String nonce, Thread owner, boolean[] reached) {
        // 知らせ（listener の呼び出し・caps の写し）は deliver の錠の中で「まだ今の接続か」を確かめてから。
        // 状態（UP・BADKEY 等）は setIf（Link の錠の中で確かめる）。deliver の錠の中から Link の錠を取らない（stop と逆の順にしない）。
        try {
            String l;
            String head = null;   // hinttext の字（次の hinted・said に 1 回だけ渡す・この接続の間だけ＝切れた・PC を替えたら捨てる）
            Object[] meta = null;   // rmeta の添え（次に来た同じ番号の reply に 1 回だけ付ける・この接続の間だけ）
            Long otherId = null;    // rother の印（自分の言葉も受けるカードの番号・meta と同じく次に来た同じ番号の reply に 1 回だけ付ける）
            while ((l = in.readLine()) != null) {
                if (th != owner) break;
                if (l.startsWith("ok ") || l.startsWith("released ")) {
                    if (!signed(l, key, nonce)) {   // 偽のサーバー＝つながったと出さずに切る
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    if (l.startsWith("ok ")) {
                        try {   // 返事の来た番号（ファイルの小分けの溜まりを数える）
                            String[] op = l.split(" ");
                            long n = Long.parseLong(op[1]);
                            if (n > ackSeq) ackSeq = n;
                        } catch (RuntimeException ignored) {
                        }
                        reached[1] = true;   // この接続は UP になった（state の書き込みより先＝つなぎのスレッドから見える）
                        setIf(owner, State.UP);
                    } else {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.released();
                        }
                    }
                } else if (l.startsWith("caps ")) {   // 1.5: サーバーができること（署名付き・古いスマホは読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    java.util.List<String> cp = caps(l);
                    synchronized (deliver) {   // 前の接続の caps を次の接続の印に写さない
                        if (th != owner) break;
                        fine = cp.contains("wheelf");
                        mods = cp.contains("mod");   // Ctrl の押したまま（以前の版で Shift も）
                        paste = cp.contains("paste");   // クリップボード経由で貼る
                        shiftOk = cp.contains("shift");   // mod shift（以前のサーバーは mod だけ）
                        choicesOk = cp.contains("choices");   // 選択肢と choose
                        screenOk = cp.contains("screen");     // 画面を映す（view・tap）
                        h264Ok = cp.contains("h264");         // 動画で映す（view の v・vframe）
                        netOk = cp.contains("net");           // view の6つ目 w（スマホは Wi-Fi にいる）
                        stillOk = cp.contains("still");       // view の6つ目 s（仕上げの1枚を受ける）
                        bigOk = cp.contains("big");           // USB の動画は view の幅を 4096 まで（拡大の時の取り直し）
                        keepOk = cp.contains("keep");         // 仕上げの穴（view の k と7つ目・keep の行）
                        slowStillOk = cp.contains("slowstill");   // モバイルの仕上げを軽くするサーバー（モバイルでも s を言ってよい）
                        roiOk = cp.contains("roi");           // 見ている範囲だけを撮る（view の r・roi の行）
                        ecoOk = cp.contains("eco");           // 省電力（view の e・b）
                        nlOk = cp.contains("nl");             // key nl（改行＝Claude のウィンドウでは Shift＋Enter）
                        gestOk = cp.contains("gest");         // key wintab・wind（3本でなぞる）
                        audioOk = cp.contains("audio");       // PC の音（audio の命令・aframe・aend・astate）
                        fbOk = cp.contains("fb");             // 直してほしい（fb の命令）
                        replyOk = cp.contains("reply");       // 返事のカード（reply・replies・said）と say
                        sayBackOk = cp.contains("sayback");   // say の b（送れた後に前の会話へ戻す）
                        zoomLinkOk = cp.contains("zoomlink");   // zoom・peers
                        seenOk = cp.contains("seen");           // seen（読むだけのカードを見た・戻す）
                        matesOk = cp.contains("mates");         // mates の行（別の端末の名前と役）
                        monsOk = cp.contains("mons");           // view の full:N・mons の行（画面の並び）
                        hintOk = cp.contains("hint");           // hint（欄が空の「送る」）・hinted の行
                        convOk = cp.contains("conv");           // 会話のパネル
                        convSayOk = cp.contains("convsay");     // 会話のパネルから打つ
                        agentsOk = cp.contains("agents");       // エージェントの窓口
                        agentsReadOnly = cp.contains("agentsro"); // CLI の有無だけを答える
                        filesOk = cp.contains("files");         // ファイル（fput・fdat・fend・fsaved）
                        afilesOk = cp.contains("afiles");       // エージェントの会話へもファイル（sessions 3・印 f）
                        slashOk = cp.contains("slash");         // 「/」の一覧
                        modelOk = cp.contains("model");         // モデル・エフォート（cm・cmset・cmsaid）
                        usageOk = cp.contains("usage");         // 使用量（usage）
                        usage2Ok = cp.contains("usage2");
                        cmAnyOk = modelOk && cp.contains("cmany");   // cmt・cmset2
                        term2Ok = cp.contains("term2");             // ターミナル（admin の端末の接続だけ）
                        objsOk = cp.contains("objs");           // 物の塊（sessions 11・co・oget）
                        objFileOk = objsOk && cp.contains(Objs.CAP_FILE);   // SendUserFile の汎用ファイル（種類 f・objfile 1）
                        previewOk = objsOk && cp.contains(Objs.CAP_PREVIEW);   // プレビュー（種類 w・preview 1）
                        slash2Ok = cp.contains("slash2");       // CLI の会話にも「/」の一覧
                        agyBoostOk = cp.contains("agyboost");   // Antigravity のオーケストラ
                        slash3Ok = cp.contains("slash3");       // Codex のアプリの会話にも「/」の一覧
                        cliNew3Ok = cp.contains("clinew3");     // 新しい会話の画面の「/」と 📎
                        permMarkOk = cp.contains("permmark");   // 許可の答えに問いの字の印
                        cliSayOk = cp.contains("clisay") && cp.contains("convsay");   // CLI の会話へ文字を送る（送るのは今の csay）
                        cliSay2Ok = cliSayOk && cp.contains("clisay2");   // 印 b の CLI の会話にも 📎・「/」（clisay を言うサーバーと一緒の時だけ）
                        cliSayNlOk = cliSayOk && cp.contains("clisaynl");   // 改行入りの文も送れる（サーバーが空白でつないで 1 行で打つ）
                        cliSayNl2Ok = cliSayNlOk && cp.contains("clisaynl2");   // 改行を保ったまま打つ（各行の頭の止めは 1 行目だけ）
                        cliStopOk = cliSayOk && cp.contains("clistop");   // 印 b の CLI の会話（裏の会話）も cli stop で止められる
                        cliQbOk = cliSayOk && cp.contains("cliqb");   // 裏の会話（印 b）が考え中でも送ってよい（later＝Claude Code が預かって作業の区切りで読む）
                        cliDlgOk = cliSayOk && cp.contains("clidlg");   // 画面を閉じて送る
                        cmPermOk = cmAnyOk && cp.contains("cmperm");   // cmp・cmperm
                        cliQOk = cp.contains("cliq");   // 考え中の CLI の会話（印 l）へも送る（ok＝今の番へ差し込んだ・later＝サーバーが預かった）
                        srvQOk = convOk && cp.contains("srvq") && cp.contains("convsay");   // サーバーの預かり（srvq 1 を言えば作業中の文をサーバーが預かる）
                        xfwdOk = convOk && cp.contains(Fwd.CAP) && cp.contains("convsay");   // 会話の転送（cfwd を送り、cfwdd を受ける）
                        sugOk = convOk && cp.contains(Sug.CAP) && cp.contains("convsay");   // 入力欄の上の候補（sugv を送り、cli sug を受ける）
                        sugWhyOk = sugOk && cp.contains(Sug.CAP_WHY);   // 候補が出ない訳（sugv 2 を送り、cli sgw を受ける）
                        cliAllSelOk = cp.contains("cliallsel");  // cliall <日数>（接続ごとに一覧の CLI の会話の日数を選ぶ）
                        smetaOk = cp.contains("smeta");         // 会話ごとの作業フォルダ・作った時刻・枝（sm の行）
                        projOk = convOk && cp.contains(Proj.CAP);   // 手で分けるプロジェクト（会話のパネルと一緒の時だけ）
                        projoOk = projOk && cp.contains(Proj.CAP_ORDER);   // 群の手での並べ替え（proj と一緒の時だけ）
                        projPinOk = projOk && cp.contains(Proj.CAP_PIN);   // ピン留めの群（proj と一緒の時だけ）
                        archOk = convOk && cp.contains(Arch.CAP);   // 会話のアーカイブ（会話のパネルと一緒の時だけ）
                        cmoreOk = convOk && cp.contains("cmore");   // 会話の前の方を読む（cmore・cbo・cme）
                        topenOk = convOk && cp.contains("topen");   // サーバー: 会話を PC のターミナルのウィンドウで開く
                        cbqOk = convOk && cp.contains("cbq");
                        presOk = convOk && cp.contains(Presence.CAP);
                        aliasOk = convOk && cp.contains(Alias.CAP);   // 会話の呼び名（会話のパネルと一緒の時だけ）
                        kaOk = convOk && cp.contains(KeepAlive.CAP);   // 裏の会話の「自動で再起動」（会話のパネルと一緒の時だけ）
                        sideOk = convOk && cp.contains("side");  // 会話のサイドバー（side 1・ctx・todo・term＝会話のパネルと一緒の時だけ）
                        ctxuOk = sideOk && cp.contains("ctxu");   // ctx の行の広い形（ウィンドウの確かさ・圧縮後の不明）＝side と一緒の時だけ
                        nativeOk = cp.contains("native");       // Codex 等の会話も一覧に（sessions 4）
                        nsayOk = cp.contains("nsay");           // Codex の会話へ送れる（sessions 5）
                        cxnoteOk = cp.contains("cxnote");       // 取り消した知らせ（sessions 6）
                        cxmodelOk = cp.contains("cxmodel");     // Codex の会話にも cm
                        cliOk = cp.contains("clilive");         // CLI の会話
                        cliAgyOk = cliOk && cp.contains("cliagy");   // Antigravity CLI（sessions 8）
                        cliAcpOk = cliOk && cp.contains("cliacp");   // サーバーの表の種類の CLI の会話（cliacp 1・cli kinds）
                        cliCapOk = cliOk && cp.contains("clicap");   // 種類ごとの「できる事の表」（clicap 1・cli kinds の後の cap の行）
                        cliMkdirOk = cliOk && cp.contains("climkdir");   // 新しい会話の作業フォルダを作る（cli mkdir・cli mkdird）
                        cliAuthOk = cliAgyOk && cp.contains("cliauth");   // ログイン無しの CLI は灰色（sessions 9）
                        cliAuth2Ok = cliAgyOk && cp.contains("cliauth2"); // ログイン切れの CLI は 3/~（sessions 10）
                        cliOptsOk = cliOk && cp.contains("cliopts");      // cli opts（選択肢の表）
                        cliNew2Ok = cliOk && cp.contains("clinew2");      // cli new2（選んで始める）
                        vouchOk = cp.contains("vouch");                   // 他端末一括連携の保証（vouch / vouchok）
                        vouchAdmOk = vouchOk && cp.contains("vouchadm");  // このスマホは admin（印が無ければ一括コピーで vouch を送らない）
                        fgOk = cp.contains("fg");               // 前のウィンドウの様子（fg の行）
                        noteOk = cp.contains("notify");         // 通知の監視（最初の行が notify の接続・nt/nx/ne）
                        capsSeen = true;
                        listener.caps(matesOk);
                    }
                } else if (l.startsWith("host ")) {   // PC の名乗り（鍵の通った後・署名付き）＝1台目の名前が分からない時に覚える
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] hp = l.split(" ");
                    String hid = hp.length == 4 ? hp[1] : null, hl = hp.length == 4 ? Proto.unb64Text(hp[2]) : null;
                    if (hid != null && PcStore.HOST.matcher(hid).matches() && !PcStore.MAIN.equals(hid)) {
                        synchronized (deliver) {   // 前の PC の名乗りを今の PC のカードに覚えさせない
                            if (th != owner) break;
                            listener.host(hid, PcStore.validLabel(hl) ? hl : null, key.clone());
                        }
                    }
                } else if (l.startsWith("aframe ")) {
                    // 音の 1 行＝頭の行の後に中身（二進）。頭の形が違えば流れを失う＝切る（vframe と同じ）。印は中身の sha256 を含む＝
                    // 読んでから確かめる（読む大きさは頭の形で PCM 19200・AAC 16384 バイトまで＝偽の頭で大きく読ませない）
                    int sp = l.lastIndexOf(' ');
                    Audio.Head hd = sp > 0 ? Audio.head(l.substring(0, sp)) : null;
                    if (hd == null) break;
                    byte[] data = in.readBytes(hd.total);   // 錠の外で読む（stop を待たせない）
                    if (!Audio.signed(l.substring(0, sp), l.substring(sp + 1), data, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Audio.Frame f = new Audio.Frame(hd, data, clock.now());
                    synchronized (deliver) {
                        if (th != owner) break;
                        listener.aframe(f);
                    }
                } else if (l.startsWith("aend ") || l.startsWith("astate ")) {   // （署名付き・形が違えば読み飛ばす＝切らない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("aend ")) {
                        long[] e = Audio.end(body);
                        if (e != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.aend(e[0], e[1]);
                            }
                        }
                    } else {
                        String[] st = Audio.state(body);
                        if (st != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.astate(st[0], st[1]);
                            }
                        }
                    }
                } else if (l.startsWith("vframe ") || l.startsWith("still ")) {
                    // 動画の1枚＝頭の行の後に中身（二進）。頭が読めなければ流れを失う＝切る。still＝仕上げの1枚（同じ形）
                    int sp = l.lastIndexOf(' ');
                    Screen.VHead hd = sp > 0 ? Screen.vhead(l.substring(0, sp)) : null;
                    if (hd == null) break;
                    if (!signed(l, key, nonce)) {   // 印を先に確かめる（偽の頭で 8MB を読ませない）
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    byte[] data = in.readBytes(hd.len);   // 錠の外で読む（stop を待たせない）
                    if (!Screen.shaOk(hd, data)) {   // 印は sha256 を含む頭に付く＝中身の差し替えも見破る
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    synchronized (deliver) {
                        if (th != owner) break;
                        listener.frame(new Screen.Frame(hd.id, hd.w, hd.h, data, !hd.still, hd.key, hd.still));
                    }
                } else if (l.startsWith("frame ") || l.startsWith("tapped ")) {   // （署名付き＝偽の画像・訳を見せない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("frame ")) {
                        Screen.Frame f = Screen.frame(body);   // base64 を戻すのは錠の外
                        if (f != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.frame(f);
                            }
                        }
                    } else {
                        Object[] a = Screen.tapped(body);
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.tapped((Long) a[0], (String) a[1]);
                            }
                        }
                    }
                } else if (l.startsWith("choices ") || l.startsWith("answer ")) {   // （署名付き＝偽の選択肢を出させない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("choices ")) {
                        Choice c = Choice.parse(body);
                        if (c != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.choices(c);
                            }
                        }
                    } else {
                        Object[] a = Choice.answer(body);
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.answer((Long) a[0], (Integer) a[1], (String) a[2]);
                            }
                        }
                    }
                } else if (l.startsWith("cur ")) {   // PC のカーソル（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Screen.Cur c = Screen.cur(l.substring(0, l.lastIndexOf(' ')));
                    if (c != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.cursor(c);
                        }
                    }
                } else if (l.startsWith("hinted ")) {   // 書くパネルの空の「送る」の訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String code = Reply.hinted(l.substring(0, l.lastIndexOf(' ')));
                    String hd = head;
                    head = null;   // 使ったら捨てる（形の違う hinted でも持ち越さない）
                    if (code != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.hinted(code, hd);
                        }
                    }
                } else if (l.startsWith("hinttext ")) {   // 送った候補の頭（署名付き・形が違えば捨てる＝切らない・古いスマホは読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    head = Reply.hintText(l.substring(0, l.lastIndexOf(' ')));
                } else if (l.startsWith("rmeta ")) {   // ボタンの注釈・カードの会話（署名付き・形が違えば捨てる＝切らない・古いスマホは読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    meta = Reply.meta(l.substring(0, l.lastIndexOf(' ')));
                } else if (l.startsWith("rother ")) {   // 自分の言葉も受けるカードの印（署名付き・形が違えば捨てる＝切らない・古いスマホは読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    otherId = Reply.otherId(l.substring(0, l.lastIndexOf(' ')));
                } else if (l.startsWith("reply ") || l.startsWith("replies ") || l.startsWith("said ")) {   // （署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("reply ")) {
                        Reply r = Reply.parse(body);   // base64 を戻すのは錠の外
                        if (r != null) r = r.withMeta(meta).withOther(otherId);   // すぐ前の rmeta（番号が同じ時だけ）・rother（同じ）
                        meta = null;
                        otherId = null;
                        if (r != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.reply(r);
                            }
                        }
                    } else if (l.startsWith("replies ")) {
                        long[] ids = Reply.order(body);
                        if (ids != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.replies(ids);
                            }
                        }
                    } else {
                        Object[] a = Reply.said(body);
                        String hd = head;
                        head = null;   // 使ったら捨てる
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.said((Long) a[0], (String) a[1], hd);
                            }
                        }
                    }
                } else if (l.startsWith("agents ") || l.startsWith("anewed ")) {   // エージェントの窓口（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("agents ")) {
                        java.util.Map<String, Boolean> av = Conv.agents(body);
                        if (av != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.agentsNoLogin(Conv.agentsNoLogin(body));   // agents の直前（描き直す時に灰色が揃う）
                                listener.agentsExpired(Conv.agentsExpired(body));   // ログイン切れの種類
                                listener.agents(av);
                            }
                        }
                    } else {
                        Object[] a = Conv.anewed(body);
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.anewed((String) a[0], (String) a[1], (String) a[2]);
                            }
                        }
                    }
                } else if (l.startsWith("cli ")) {   // CLI の会話（署名付き・形は受け手が読む）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    synchronized (deliver) {
                        if (th != owner) break;
                        // 「cli sug」は caps に sug の接続だけ（clilive が無くても＝Claude・Codex のアプリの会話にも出る）・ほかの cli の行は今のまま
                        // 「cli sgw」（候補が出ない訳）は caps に sugw の接続だけ（sugv 2 を言った接続にだけサーバーが送る）
                        if (l.startsWith("cli sug ") ? sugOk : l.startsWith("cli sgw ") ? sugWhyOk : cliOk) listener.cli(l.substring(0, l.lastIndexOf(' ')));
                    }
                } else if (l.startsWith("cap ")) {   // 種類ごとの「できる事の表」（署名付き・形は Caps で読む・caps に clicap の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    synchronized (deliver) {
                        if (th != owner) break;
                        if (cliCapOk) listener.cliCap(l.substring(0, l.lastIndexOf(' ')));
                    }
                } else if (l.startsWith("can ")) {   // 会話のカードごとの「できる事」（署名付き・形は Can で読む・caps に clicap の接続だけ＝cap の行と同じ作法）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    synchronized (deliver) {
                        if (th != owner) break;
                        if (cliCapOk) listener.cliCan(l.substring(0, l.lastIndexOf(' ')));
                    }
                } else if (l.startsWith("fg ")) {   // 前のウィンドウが Claude のアプリか（署名付き・形が違えば読み飛ばす・caps に fg の時だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    int on = fgLine(l.substring(0, l.lastIndexOf(' ')));
                    if (on >= 0) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (fgOk) {   // caps に fg を言っていない接続の行は使わない
                                fgOn = on == 1;
                                listener.fg(on == 1);
                            }
                        }
                    }
                } else if (l.startsWith("fgno ")) {   // Claude の時だけ打つ字を打たなかった（署名付き）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    if (l.substring(0, l.lastIndexOf(' ')).equals("fgno")) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.fgNo();
                        }
                    }
                } else if (l.startsWith("slash ")) {   // 「/」の一覧（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Slash.Got g = Slash.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (g != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.slash(g);
                        }
                    }
                } else if (l.startsWith("cmt ") || l.startsWith("cmp ") || l.startsWith("tok ") || l.startsWith("terr ") || l.startsWith("tout ") || l.startsWith("tend ")) {
                    // 会話の替え方（サーバー）・ターミナル（サーバー）（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("cmt ")) {
                        String[] a = Model.cmt(body);
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.cmhow(a[0], a[1]);
                            }
                        }
                    } else if (l.startsWith("cmp ")) {   // 会話の権限（今と選べる物）
                        Model.Perm pm = cmPermOk ? Model.cmp(body) : null;   // 言わないサーバーの行は覚えない
                        if (pm != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.cmperm(pm);
                            }
                        }
                    } else {
                        Term.Ev ev = Term.parse(body);
                        if (ev != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.term(ev);
                            }
                        }
                    }
                } else if (l.startsWith("cm ") || l.startsWith("cmsaid ") || l.startsWith("usage ") || l.startsWith("usage2 ")) {
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("cm ")) {
                        Model.Cur c = Model.cm(body);
                        if (c != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.cmodel(c);
                            }
                        }
                    } else if (l.startsWith("cmsaid ")) {
                        String[] a = Model.cmsaid(body);
                        if (a != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.cmsaid(a[0], a[1]);
                            }
                        }
                    } else {
                        Model.Usage u = Model.usage(body);
                        if (u != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.usage(u);
                            }
                        }
                    }
                } else if (l.startsWith("nt ") || l.startsWith("nx ") || l.startsWith("ne ")) {   // 通知の差（署名付き・形は Note で読む）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    synchronized (deliver) {
                        if (th != owner) break;
                        listener.note(body);
                    }
                } else if (l.startsWith("fsaved ")) {   // 送ったファイルの訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Object[] a = Files.saved(l.substring(0, l.lastIndexOf(' ')));
                    if (a != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.fsaved((Integer) a[0], (String) a[1], (String) a[2]);
                        }
                    }
                } else if (l.startsWith("csaid ")) {   // 会話のパネルから打った訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Object[] a = Conv.csaid(l.substring(0, l.lastIndexOf(' ')));
                    if (a != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.csaid((String) a[0], (String) a[1], (String) a[2]);
                        }
                    }
                } else if (l.startsWith("cfwdd ")) {   // 会話の転送の訳（署名付き・形が違えば読み飛ばす・caps に xfwd の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] fw = Fwd.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (fw != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (xfwdOk) listener.cfwdd(fw[0], fw[1], fw[2]);
                        }
                    }
                } else if (l.startsWith("sm ")) {
                    // 会話の素性（署名付き・形の外・範囲外は読み飛ばす・caps に smeta の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    ListGroup.Meta mt = ListGroup.sm(l.substring(0, l.lastIndexOf(' ')));
                    if (mt != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (smetaOk) listener.convMeta(mt);
                        }
                    }
                } else if (Proj.isLine(l)) {
                    // 手で分けるプロジェクト（署名付き・形の外・範囲外は読み飛ばす・caps に proj の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Proj.Ev pe = Proj.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (pe != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (projOk || archOk && pe.kind == Proj.Ev.DONE) listener.proj(pe);   // arch だけのサーバーでも projd（アーカイブの命令の訳）は来る
                        }
                    }
                } else if (Arch.isLine(l)) {
                    // 会話のアーカイブ（署名付き・形の外・範囲外は読み飛ばす・caps に arch の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Arch.Ev ae = Arch.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (ae != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (archOk) listener.arch(ae);
                        }
                    }
                } else if (SrvQ.isLine(l)) {
                    // サーバーの預かり（署名付き・形は SrvQ が読む・caps に srvq の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    synchronized (deliver) {
                        if (th != owner) break;
                        if (srvQOk) listener.srvq(l.substring(0, l.lastIndexOf(' ')));
                    }
                } else if (Side.isLine(l)) {
                    // 会話のサイドバー（署名付き・形の外・大きすぎる行は読み飛ばす・caps に side の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Side.Ev sv = Side.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (sv != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (sideOk) listener.side(sv);
                        }
                    }
                } else if (l.startsWith("co ") || l.startsWith("oput ") || l.startsWith("odat ") || l.startsWith("oend ") || l.startsWith("oerr ")) {
                    // 物の塊（co＝会話の流れの 1 行・oput 以下＝oget への中身・署名付き・形が違えば読み飛ばす・caps に objs の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("co ")) {
                        Conv.Block cb = Objs.co(body);
                        if (cb != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                if (objsOk) listener.convBlock(cb);
                            }
                        }
                    } else {
                        Objs.Ev ev = Objs.parse(body);
                        if (ev != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                if (objsOk) listener.obj(ev);
                            }
                        }
                    }
                } else if (l.startsWith("cbo ") || l.startsWith("cme ")) {
                    // 会話の前の方（署名付き・形が違えば読み飛ばす・caps に cmore の接続だけ）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    Object got = l.startsWith("cbo ") ? Conv.olderBlock(body) : Conv.moreEnd(body);
                    if (got != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (cmoreOk && got instanceof Conv.Block) listener.convOlder((Conv.Block) got);
                            else if (cmoreOk) listener.convMoreEnd((Integer) ((Object[]) got)[0], (Long) ((Object[]) got)[1], (String) ((Object[]) got)[2]);
                        }
                    }
                } else if (l.startsWith("topened ")) {   // サーバー（caps topen）: ターミナルのウィンドウで開いた訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Object[] got = Conv.topened(l.substring(0, l.lastIndexOf(' ')));
                    if (got != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.topened((String) got[0], (String) got[1], (String) got[2]);
                        }
                    }
                } else if (l.startsWith("pres ") || l.startsWith("ka ") || l.startsWith("al ") || l.startsWith("cbq ")) {
                    // 会話ごとの付け足し（署名付き・形の外は読み飛ばす・言った語の接続だけ＝caps が無い間は捨てる）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("pres ")) {
                        Presence.Line pl = Presence.pres(body);
                        if (pl != null && presOk) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.convPres(pl);
                            }
                        }
                    } else if (l.startsWith("ka ")) {
                        String[] k = KeepAlive.ka(body);
                        if (k != null && kaOk) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.convKa(k[0], KeepAlive.state(k[1]));
                            }
                        }
                    } else if (l.startsWith("al ")) {
                        String[] al = Alias.al(body);
                        if (al != null && aliasOk) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.convAlias(al[0], al[1]);
                            }
                        }
                    } else {
                        long[] q = Conv.cbq(body);
                        if (q != null && cbqOk) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.convQueued((int) q[0], q[1]);
                            }
                        }
                    }
                } else if (l.startsWith("aliasd ")) {   // 呼び名の訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] got = Alias.aliasd(l.substring(0, l.lastIndexOf(' ')));
                    if (got != null && aliasOk) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.aliasd(got[0], got[1]);
                        }
                    }
                } else if (l.startsWith("kad ")) {   // 「自動で再起動」の入り切りの訳（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] got = KeepAlive.kad(l.substring(0, l.lastIndexOf(' ')));
                    if (got != null && kaOk) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.kad(got[0], got[1]);
                        }
                    }
                } else if (l.startsWith("sessions ") || l.startsWith("conv ") || l.startsWith("cb ") || l.startsWith("cs ")
                        || l.startsWith("fronted ")) {   // 会話のパネル（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    Object got;
                    char k = body.charAt(1);   // e＝sessions・o＝conv・b＝cb・s＝cs・r＝fronted
                    if (k == 'e') {
                        java.util.List<Conv.Item> lst = Conv.sessions(body, projOk);   // proj の接続は入れた会話を足した一覧（MAX_LIST_PROJ 本まで）
                        got = cliSayOk && lst != null ? Conv.markCliSay(lst, cliQbOk) : lst;   // CLI の会話へ送れるサーバーなら印 o のカードを送れるカードに
                    }
                    else if (k == 'o') got = Conv.start(body);
                    else if (k == 'b') got = Conv.block(body);
                    else if (k == 's') got = Conv.state(body);
                    else got = Conv.fronted(body);
                    if (got != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (k == 'e') {
                                @SuppressWarnings("unchecked") java.util.List<Conv.Item> it = (java.util.List<Conv.Item>) got;
                                listener.convList(it);
                            } else if (k == 'o') listener.convStart((String) ((Object[]) got)[0], (Integer) ((Object[]) got)[1]);
                            else if (k == 'b') listener.convBlock((Conv.Block) got);
                            else if (k == 's') listener.convState((Integer) ((Object[]) got)[0], (String) ((Object[]) got)[1]);
                            else listener.fronted((String) ((Object[]) got)[0], (String) ((Object[]) got)[1]);
                        }
                    }
                } else if (l.startsWith("keep ")) {   // 仕上げの穴（署名付き・形が違えば読み飛ばす＝切らない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    Screen.Keep k = Screen.keep(l.substring(0, l.lastIndexOf(' ')));
                    if (k != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.keep(k);
                        }
                    }
                } else if (l.startsWith("roi ") || l.startsWith("move ")) {   // 切った所・動いている（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("roi ")) {
                        Screen.Roi r = Screen.roi(body);
                        if (r != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.roi(r);
                            }
                        }
                    } else {
                        long fid = Screen.move(body);
                        if (fid >= 0) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.moved(fid);
                            }
                        }
                    }
                } else if (l.startsWith("peers ") || l.startsWith("zoom ")) {   // 映している別の端末の数・別の端末のパッドの拡大（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] p = l.split(" ");
                    int v = p.length == 3 ? Screen.zoomArg(p[0], p[1]) : -1;
                    if (v >= 0) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            if (p[0].equals("peers")) {
                                peers = v;
                                listener.peers(v);
                            } else {
                                listener.zoom(v);
                            }
                        }
                    }
                } else if (l.startsWith("mates ")) {   // 別の端末の名前と役（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] p = l.split(" ");
                    java.util.Map<String, String> m = p.length == 3 ? Mates.parse(p[1]) : null;
                    if (m != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            listener.mates(m);
                        }
                    }
                } else if (l.startsWith("mons ")) {   // PC の画面の並び（署名付き・形が違えば読み飛ばす）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] p = l.split(" ");
                    Screen.Mons m = p.length == 3 ? Screen.Mons.parse(p[1]) : null;
                    if (m != null) {
                        synchronized (deliver) {
                            if (th != owner) break;
                            mons = m;
                            listener.mons(m);
                        }
                    }
                } else if (l.startsWith("lat ")) {   // 画像に入った入力（署名付き・形が違えば読み飛ばす＝測りの行で切らない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String[] p = l.split(" ");
                    if (p.length == 6) {
                        try {
                            long fid = Long.parseLong(p[1]), sq = Long.parseLong(p[2]);
                            int w = Integer.parseInt(p[3]), pc = Integer.parseInt(p[4]);
                            long at = sentAt(sq);
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.lat(fid, sq, w, pc, at);
                            }
                        } catch (NumberFormatException ignored) {
                        }
                    }
                } else if (l.startsWith("addrs ")) {   // 今の住所の知らせ（署名付き＝偽の住所を教え込めない）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    java.util.List<Addrs.Cand> told = Addrs.parse(l.substring(0, l.lastIndexOf(' ')));
                    if (!told.isEmpty()) {
                        synchronized (deliver) {   // 前の PC の住所を今の PC のカードに覚えさせない
                            if (th != owner) break;
                            listener.addrs(told);
                        }
                    }
                } else if (l.startsWith("vouched ") || l.startsWith("vouchoked ")) {   // 一括連携の保証の返事（署名付き）
                    if (!signed(l, key, nonce)) {
                        setIf(owner, State.BADKEY);
                        break;
                    }
                    String body = l.substring(0, l.lastIndexOf(' '));
                    if (l.startsWith("vouched ")) {
                        QrBulk.VouchReply vr = QrBulk.parseVouched(body);
                        if (vr != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.vouched(vr.dev, vr.word);
                            }
                        }
                    } else {
                        QrBulk.VouchOkReply vo = QrBulk.parseVouchOked(body);
                        if (vo != null) {
                            synchronized (deliver) {
                                if (th != owner) break;
                                listener.vouchoked(vo.dev, vo.word, vo.left);
                            }
                        }
                    }
                } else if (l.equals("ng key")) {
                    setIf(owner, State.BADKEY);
                } else if (l.equals("ng time")) {
                    setIf(owner, State.BADTIME);
                } else if (l.startsWith("ng")) {
                    setIf(owner, State.DOWN);
                }
            }
        } catch (IOException ignored) {
            // 読めない（返事が readTimeoutMs 来ない・切れた）＝つなぎ直す
        } finally {
            if (state == State.UP) setIf(owner, State.DOWN);
            try {
                s.close();
            } catch (IOException ignored) {
            }
            q.offer(WAKE);   // 書き手を起こす（閉じた後＝書き手は s.isClosed() を見て抜ける）
        }
    }

    private void nap(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException ignored) {
        }
    }
}
