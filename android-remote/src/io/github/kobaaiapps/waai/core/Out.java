package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * PC へ送る口を**1か所**にまとめる（Android に頼らない・以前の8・10）。
 * - 使う道は常に1本（route）。USB・Wi-Fi は命令の行（Tcp）、Bluetooth は報告（Bt）。
 * - **並べ替えの間（editing）はここで全部断る**。入る時に全部離してから断り始める。
 * - Bluetooth は押したままを自分で持ち、HOLD_MS 動かさなければ離す（PC のサーバーの HOLD と同じ 20 秒）。離すのが断られたら送り直す。
 * - 文字は Bluetooth では ASCII だけ（配列は JIS が既定）。日本語・絵文字は送らず NOT_ASCII（カードに「日本語は USB か Wi-Fi の時だけ」）。文字の後に Enter は付けない（1.8）。
 *   BLE の自前の通り道（side）がつながっている間は、修飾を押していない文字・キーをそちらで送る（日本語も・setSide）。
 * - Bluetooth の動き・スクロールは**ためて、送り担当（Android では専用の thread）が PERIOD_MS ごとに1回まとめて送る**（1.3・カクカクの直し）。
 *   1つの報告は各軸 −127〜127（溜まりが大きければ同じ回に幾つかに分けて全部出す）・指の端数は Gesture が持ち越す。
 *   ボタンは待たずにすぐ送り、その前にためた動きを全部出す（順番を崩さない）。
 *   画面の thread は動きのたびに sendReport（binder・Android 13 からは返事を待つ）を呼ばない・送り担当は錠の外で送る。
 */
public final class Out {
    public enum Route { USB, WIFI, BT }

    public enum Res { OK, DOWN, EDITING, NOT_ASCII, MODS, NO_NEWLINE }   // MODS・NO_NEWLINE は書くパネルの writeText だけ

    public interface Tcp {
        boolean up();

        boolean send(String cmd);

        void move(int dx, int dy);

        /** サーバーが細かいホイール（wheelf・hwheelf）を受けると言った（1.5・caps wheelf）。古いサーバーは false。 */
        default boolean fine() {
            return false;
        }

        /** サーバーが mod shift 1/0 を受けると言った（caps に shift）。 */
        default boolean shiftOk() {
            return false;
        }

        /** サーバーが paste（クリップボード経由で貼る）を受けると言った（caps に paste）。 */
        default boolean paste() {
            return false;
        }

        /** 何回目の接続か（つなぎ直すと変わる）。 */
        default int conn() {
            return 0;
        }

        /** サーバーが Ctrl の押したまま（mod ctrl 1/0）を受けると言った（caps に mod）。 */
        default boolean mods() {
            return false;
        }

        /** サーバーが選択肢の答え（choose）を受けると言った（caps に choices）。 */
        default boolean choices() {
            return false;
        }

        /** サーバーが返事のカードを送り say を受けると言った（caps に reply）。 */
        default boolean replies() {
            return false;
        }

        /** サーバーが say の b（送れた後に前の会話へ戻す）を受けると言った（caps に sayback）。 */
        default boolean sayBack() {
            return false;
        }

        /** サーバーが seen（読むだけのカードを見た・戻す）を受けると言った（caps に seen）。 */
        default boolean seen() {
            return false;
        }

        /** サーバーが hint（欄が空の「送る」＝PC の Claude の灰色の候補を入れて送る）を受けると言った（caps に hint）。 */
        default boolean hint() {
            return false;
        }

        /** サーバーが会話のパネル（sessions・watch・front）を受けると言った（caps に conv）。 */
        default boolean conv() {
            return false;
        }

        /** サーバーが会話のパネルから打つ（csay）を受けると言った（caps に convsay）。 */
        default boolean convSay() {
            return false;
        }

        /** サーバーがエージェントの窓口（agents・anew・sessions 2）を受けると言った（caps に agents）。 */
        default boolean agents() {
            return false;
        }

        default boolean agentsReadOnly() {
            return false;
        }

        /** サーバーが CLI の会話（cli の行・sessions 7）を受けると言った（caps に clilive）。 */
        default boolean cliLive() {
            return false;
        }

        /** サーバーが Antigravity CLI（sessions 8・種類 gcli）も出せると言った（caps に cliagy）。 */
        default boolean cliAgy() {
            return false;
        }

        /** サーバーが表の種類の CLI の会話（cliacp 1 を受け、cli kinds の行を送る）も出せると言った（caps に cliacp）。 */
        default boolean cliAcp() {
            return false;
        }

        /** サーバーが AI の種類ごとの「できる事の表」（clicap 1 を受け、cli kinds の後に cap の行を送る）を出せると言った（caps に clicap）。 */
        default boolean cliCap() {
            return false;
        }

        /** サーバーが入っているがログインしていない CLI を知らせると言った（sessions 9・caps に cliauth）。 */
        default boolean cliAuth() {
            return false;
        }

        /** サーバーがログイン切れの CLI（3/~）を知らせると言った（sessions 10・caps に cliauth2）。 */
        default boolean cliAuth2() {
            return false;
        }

        /** サーバーが新しい会話の選択肢の表（cli opts）を答えると言った（caps に cliopts）。 */
        default boolean cliOpts() {
            return false;
        }

        /** サーバーが cli new2（選んで始める）を受けると言った（caps に clinew2）。 */
        default boolean cliNew2() {
            return false;
        }

        /** サーバーが他端末一括連携の保証（vouch / vouchok）を受けると言った（caps に vouch）。 */
        default boolean vouch() {
            return false;
        }

        /** サーバーがこのスマホを admin と言った（caps に vouchadm）。 */
        default boolean vouchAdm() {
            return false;
        }

        /** サーバーがファイル（fput・fdat・fend・fsaved）を受けると言った（caps に files）。 */
        default boolean files() {
            return false;
        }

        /** サーバーがエージェントの会話へもファイルを受けると言った（caps に afiles・sessions 3 で印 f を受ける）。 */
        default boolean afiles() {
            return false;
        }

        /** サーバーが会話のパネルの「/」の一覧（slash）を受けると言った（caps に slash）。 */
        default boolean slash() {
            return false;
        }

        /** サーバーが見ている会話のモデル・エフォート（cm・cmset）を言った（caps に model）。 */
        default boolean model() {
            return false;
        }

        /** サーバーが会話ごとの替え方（cmt）を送り cmset2 を受けると言った（caps に cmany）。 */
        default boolean cmAny() {
            return false;
        }

        /** サーバーが会話の途中の権限（cmp を送り cmperm を受ける・caps に cmperm）を言った（model・cmany と一緒に言うサーバーだけ）。 */
        default boolean cmPerm() {
            return false;
        }

        /** サーバーがターミナル（tnew・tin・tsize・tclose）を受けると言った（caps に term2・admin の端末だけ）。 */
        default boolean term2() {
            return false;
        }

        /** サーバーが使用量（usage）を答えると言った（caps に usage）。 */
        default boolean usage() {
            return false;
        }

        default boolean usage2() {
            return false;
        }

        /** サーバーが物の塊（co の行・oget の命令・sessions 11）を受けると言った（caps に objs）。 */
        default boolean objs() {
            return false;
        }

        /** サーバーが SendUserFile の汎用ファイル（objfile 1・種類 f）を受けると言った（caps に objfile）。 */
        default boolean objFile() {
            return false;
        }

        /** サーバーがプレビュー（preview 1・種類 w）を受けると言った（caps に preview）。 */
        default boolean preview() {
            return false;
        }

        /** サーバーが会話ごとの作業フォルダ・作った時刻・枝（smeta 1 を受け、sm の行を送る）と言った（caps に smeta）。 */
        default boolean smeta() {
            return false;
        }

        /** サーバーが手で分けるプロジェクト（proj 1 を受け、projs・pj・pjx・pa・projd を送る）と言った（caps に proj）。 */
        default boolean proj() {
            return false;
        }

        /** サーバーが、プロジェクトの群の手での並べ替え（proj <n> order <版> <id,…>）を受けると言った（caps に projo・proj と一緒）。 */
        default boolean projo() {
            return false;
        }

        /** サーバーがピン留めの群（proj <n> pin|unpin <lid>）を受けると言った（caps に projpin・proj と一緒）。 */
        default boolean projPin() {
            return false;
        }

        /** サーバーが会話のアーカイブ（arch 1 を受け、archs・ar・arx・projd を送る）と言った（caps に arch）。 */
        default boolean arch() {
            return false;
        }

        /** サーバーが会話のサイドバーの行（side 1 を受け、ctx・todo・term を送る）と言った（caps に side）。 */
        default boolean side() {
            return false;
        }

        /** サーバーが ctx の行の広い形（side 2 を受ける）を送ると言った（caps に ctxu）。 */
        default boolean ctxu() {
            return false;
        }

        /** サーバーが会話の前の方を読む（cmore を受け、cbo・cme を送る）と言った（caps に cmore）。 */
        default boolean cmore() {
            return false;
        }

        /** サーバー: サーバーが会話を PC の画面のターミナルのウィンドウで開ける（topen を受け、topened を送る）と言った（caps に topen）。 */
        default boolean topen() {
            return false;
        }

        /** サーバーが裏の会話の「自動で再起動」（keepalive <lid> on|off を受け、kad を送る）を言った（caps に keepalive）。 */
        default boolean keepalive() {
            return false;
        }

        /** サーバーが「cbq 1」を受け、作業中に送った発言の印（cbq の行）を送ると言った（caps に cbq）。 */
        default boolean cbq() {
            return false;
        }

        /** サーバーが「presence 1」を受け、会話ごとのオンライン・オフライン（pres の行）を送ると言った（caps に presence）。 */
        default boolean presence() {
            return false;
        }

        /** サーバーが会話の呼び名（alias を受け、aliasd を送る）と言った（caps に alias）。 */
        default boolean alias() {
            return false;
        }

        /** 一覧に出す CLI の会話の日数を接続ごとに選べる（cliall <日数>・caps に cliallsel）。 */
        default boolean cliAllSel() {
            return false;
        }

        /** CLI の会話（記録から出た会話）へ文字を送れる（caps に clisay・送るのは csay）。 */
        default boolean cliSay() {
            return false;
        }

        /** 印 b の CLI の会話にも 📎・「/」を送れる（caps に clisay2・clisay と一緒）。 */
        default boolean cliSay2() {
            return false;
        }

        /** CLI の会話へ送る文の改行をサーバーが空白につないで 1 行で打つ（caps に clisaynl・clisay と一緒）。 */
        default boolean cliSayNl() {
            return false;
        }

        /** 改行を保ったまま貼り付けの中で打つ＝各行の頭の / @ ! # の止めは 1 行目だけ（caps に clisaynl2・clisaynl と一緒）。 */
        default boolean cliSayNl2() {
            return false;
        }

        /** 印 b の CLI の会話（裏の会話）も cli stop で止められる（caps に clistop・clisay と一緒）。 */
        default boolean cliStop() {
            return false;
        }

        /** サーバー caps permmark: 許可の答えの最後に問いの字の印を受ける。 */
        default boolean permMark() {
            return false;
        }

        /** PC で開いている画面を閉じて預かりの文を送る（clidlg・caps に clidlg・clisay と一緒）。 */
        default boolean cliDlg() {
            return false;
        }

        /** 考え中の CLI の会話（印 l）へも送ってよい（caps に cliq）。 */
        default boolean cliQ() {
            return false;
        }

        /** サーバーの預かり（caps に srvq）: srvq 1・qdel・qnow を受け、q・qn・qed の行を送る。 */
        default boolean srvQ() {
            return false;
        }

        /** サーバーが会話の転送（cfwd を受け、cfwdd を返す）を受けると言った（caps に xfwd）。 */
        default boolean xfwd() {
            return false;
        }

        /** サーバーが入力欄の上の候補（sugv を受け、cli sug を返す）を出すと言った（caps に sug）。 */
        default boolean sug() {
            return false;
        }

        /** サーバーが候補が出ない訳（sugv 2 を受け、cli sgw を返す）を出すと言った（caps に sugw）。 */
        default boolean sugWhy() {
            return false;
        }

        /** サーバーが CLI の会話にも「/」の一覧を返すと言った（caps に slash2）。 */
        default boolean slash2() {
            return false;
        }

        /** サーバーが Codex のアプリの会話（送れるカード）にも「/」の一覧を返すと言った（caps に slash3）。 */
        default boolean slash3() {
            return false;
        }

        /** サーバーが新しい会話の画面の「/」の一覧（slash new:<種類>）と最初の文の「添付: 」の行を受けると言った（caps に clinew3）。 */
        default boolean cliNew3() {
            return false;
        }

        /** サーバーが新しい会話の作業フォルダを作る命令（cli mkdir）を受けると言った（caps に climkdir）。 */
        default boolean cliMkdir() {
            return false;
        }

        /** サーバーが Antigravity CLI の新しい会話のオーケストラ（最初の文の頭の /boost・/swarm）を受けると言った（caps に agyboost）。 */
        default boolean agyBoost() {
            return false;
        }

        /** サーバーが Codex 等の会話も一覧に並べると言った（caps に native・sessions 4 を受ける）。 */
        default boolean nativeConv() {
            return false;
        }

        /** サーバーが Codex の会話へ送れると言った（caps に nsay・sessions 5 を受ける）。 */
        default boolean nativeSay() {
            return false;
        }

        /** サーバーが取り消した知らせ（cb の種類 n）を送ると言った（caps に cxnote・sessions 6 を受ける）。 */
        default boolean nativeNote() {
            return false;
        }

        /** サーバーが Codex の会話にも cm（読むだけのモデル・強さ）を送ると言った（caps に cxmodel）。 */
        default boolean cxModel() {
            return false;
        }

        /** サーバーが fg を言い（caps に fg）、最後の fg の行が「PC の前のウィンドウが Claude のアプリ」だった。 */
        default boolean claudeFront() {
            return false;
        }

        /** 送る列にまだ残っている行の数（ファイルの小分けを溜めすぎない）。 */
        default int queued() {
            return 0;
        }

        /** サーバーが zoom（パッドの拡大を映している別の端末へ渡す）を受けると言った（caps に zoomlink）。 */
        default boolean zoomLink() {
            return false;
        }

        /** 同じ PC を映している別の端末の数（サーバーの peers の行・知らなければ 0）。 */
        default int peers() {
            return 0;
        }

        /** サーバーが画面を映して tap を受けると言った（caps に screen）。 */
        default boolean screen() {
            return false;
        }

        /** サーバーが key nl（改行＝前のウィンドウが Claude なら Shift＋Enter）を受けると言った（caps に nl）。 */
        default boolean nlOk() {
            return false;
        }

        /** サーバーが key wintab・wind（3本でなぞる）を受けると言った（caps に gest）。 */
        default boolean gestOk() {
            return false;
        }

        /** サーバーが fb（直してほしい）を受けると言った（caps に fb）。 */
        default boolean fbOk() {
            return false;
        }

        /** 細かいホイールを送る（Link は動きと同じ入れ物で足し合わせる）。 */
        default void wheelFine(int v, int h) {
            if (v != 0) send("wheelf " + v);
            if (h != 0) send("hwheelf " + h);
        }
    }

    public interface Bt {
        boolean up();

        boolean report(int id, byte[] data);

        /** Windows が Resolution Multiplier を書いた後の {縦, 横} の倍率（書いていなければ 1）。 */
        default int[] mult() {
            return new int[]{1, 1};
        }

        /**
         * まだ送っていない報告を捨てる（BLE は報告を列に積んで1通ずつ送る＝全部離す前に、溜まった押す・動きを PC へ出さない）。
         * この後に全部離す報告を送る。
         */
        default void drop() {
        }

        /** まだ送っていない報告の数（BLE の列の長さ）。文字の担当はこれが BACKLOG_MAX を超えている間は待つ。 */
        default int backlog() {
            return 0;
        }

        /**
         * 離す報告を（PC の通知の許しが切れた等で）送れずに捨てたか。読んだら下ろす。
         * true なら Out は「汚れ」を立て、tick が全部離すを通るまで送り直す。
         */
        default boolean releaseLost() {
            return false;
        }

        /**
         * つながっていて、PC がその報告の通知（CCCD）だけ入れていない＝その報告は送れる物が無い（断られて当たり前）。
         * 汚れの送り直しはその報告を送らず（断られた数に入れず）、つながって MUTE_GRACE_MS 過ぎたら通った扱いにする。
         */
        default boolean muted(int id) {
            return false;
        }
    }

    /** Bluetooth がつながってから、通知を入れていない報告を「通った」扱いにするまで（Windows が CCCD を書き終える間）。 */
    public static final long MUTE_GRACE_MS = 10000;

    /** 文字の担当が待ち始める列の長さ。 */
    public static final int BACKLOG_MAX = 32;
    /** 列が空くのを待つ刻みと上限（ms）。 */
    public static final long BACKLOG_STEP_MS = 10, BACKLOG_WAIT_MS = 2000;

    /** 文字の報告を順に送る担当（Android では裏の thread 1本・試験はその場で）。 */
    public interface Runner {
        void run(Runnable r);
    }

    public interface Clock {
        long now();
    }

    public interface Listener {
        /** 押したままを時間切れで離した（Bluetooth）。 */
        void released();
    }

    public static final long HOLD_MS = 20000;
    public static final int RETRY = 3;
    /** Bluetooth の動きをまとめて送る間（ms・125 回/秒＝ふつうの USB マウスと同じ）。 */
    public static final long PERIOD_MS = 8;

    private final Tcp usb, wifi;
    private final Bt bt;
    private final Runner runner;
    private final Clock clock;
    private volatile Listener listener;
    private volatile Route route;
    private volatile boolean editing;
    private volatile Hid.Keymap keymap = Hid.Keymap.jis();
    private volatile boolean imeOff;   // Bluetooth で文字を打つ前に PC の日本語入力を切る（⚙ の既定は入＝RemoteService.applyPrefs が入れる）

    public void setImeOff(boolean on) {
        imeOff = on;
    }

    private volatile boolean usePaste;   // USB・Wi-Fi は PC のクリップボードから貼る（⚙・既定は切）

    public void setPaste(boolean on) {
        usePaste = on;
    }
    private volatile long pace;          // 文字の報告の間（ms）
    private int buttons;                  // Bluetooth で押している物（BTN_L・BTN_R）
    private long lastMove;
    private volatile boolean holding;    // 押したまま中（どの道でも）
    private volatile int gen;            // 道・並べ替えが変わったら増やす＝送りかけの文字を止める
    private int pendX, pendY, pendW, pendP;   // Bluetooth でためた動き・縦・横スクロール（送り担当が出す）
    private long sent, failed;            // 送った・断られた数（⚙ に毎秒の数を出す）

    public Out(Tcp usb, Tcp wifi, Bt bt, Runner runner, Clock clock) {
        this.usb = usb;
        this.wifi = wifi;
        this.bt = bt;
        this.runner = runner;
        this.clock = clock;
    }

    public void setListener(Listener l) {
        listener = l;
    }

    public void setKeymap(Hid.Keymap k) {
        keymap = k;
    }

    public Hid.Keymap keymap() {
        return keymap;
    }

    public void setPace(long ms) {
        pace = ms;
    }

    public Route route() {
        return route;
    }

    public boolean editing() {
        return editing;
    }

    /** 押したまま中（タッチパッドとして指が乗っている間も＝叩いて引く途中で道を切り替えない）。 */
    public boolean holding() {
        Ptp p = ptp;
        return holding || (p != null && p.active());
    }

    /** ボタンを押したまま中だけ（タッチパッドとして指が乗っているだけの間は含めない＝画面の向きを留めるかの判断・core/Turn.held）。 */
    public boolean buttonHeld() {
        return holding;
    }

    /** 道を切り替える（前の道で全部離してから）。null＝どこにも送らない。 */
    public synchronized void setRoute(Route r) {
        awaitSend();
        if (r == route) return;
        releaseAll();
        dropPtp();
        gen++;
        route = r;
        fineV = fineH = 0;   // 前の道のスクロールの端数は持ち越さない
        notifyAll();         // 送り担当を起こす（Bluetooth に替わった時すぐ動けるように）
    }

    /** 並べ替えに入る時は全部離してから断り始める。抜ける時は何も送らない。 */
    public synchronized void setEditing(boolean on) {
        awaitSend();
        if (on == editing) return;
        if (on) releaseAll();
        gen++;
        editing = on;
        notifyAll();   // 抜けた時に送り担当を起こす
    }

    /** 今の道が送れる状態か。 */
    public boolean ready() {
        Route r = route;
        if (r == null || editing) return false;
        return r == Route.BT ? bt.up() : tcp(r).up();
    }

    /** 道の選びに関わらず、USB か網（Wi-Fi・Tailscale）の接続のどちらかが上がっているか（前回の道の覚え用）。 */
    public synchronized boolean netUp() {
        return usb.up() || wifi.up();
    }

    private Tcp tcp(Route r) {
        return r == Route.USB ? usb : wifi;
    }

    // ---- BLE の自前の通り道（スマホの GATT の別のサービスの上の命令の行・PC が購読して鍵が通った時だけ UP）
    // Bluetooth の道で、修飾（Ctrl・Shift）を押していない時の文字・キー・Ctrl＋Enter はこちら（日本語も送れる・字とキーの順が崩れない）。
    // マウス・スクロール・修飾の押したままは今までどおり HID。★こちらは PC のサーバーが SendInput で打つ＝鍵の画面・UAC には届かない。

    private volatile Tcp side;

    public void setSide(Tcp t) {
        side = t;
    }

    /** 今、文字を自前の道で送れるか（Bluetooth の道・自前の道がつながっている）。 */
    public boolean sideUp() {
        Tcp s = side;
        return route == Route.BT && !editing && s != null && s.up();
    }

    /** 文字・キーを自前の道へ回すか（修飾を押していない時だけ＝Ctrl＋C 等は HID のまま）。this の錠の中で。 */
    private boolean viaSide() {
        return sideUp() && !modsOn();
    }

    /** 選択肢の答えを送る口（USB・Wi-Fi は今の道・Bluetooth は自前の道）。サーバーが choices を言わなければ null。 */
    private Tcp chooser() {
        Route r = route;
        if (r == null || editing) return null;
        Tcp t = r == Route.BT ? side : tcp(r);
        return t != null && t.up() && t.choices() ? t : null;
    }

    /** 選択肢を出してよいか（答えを送れる道がある）。 */
    public synchronized boolean canChoose() {
        return chooser() != null;
    }

    /**
     * 選択肢の番号 id の n 番（0 から）を PC へ。サーバーが確かめて打ち、訳（answer）を返す。
     * Bluetooth の道では Ctrl・Shift を HID で押しているかもしれない＝送る前に HID で離して段を切に
     * （サーバーの SendInput の字が Ctrl＋字にならない）。USB・Wi-Fi はサーバーが打つ前に離す＝答えが ok の時に choiceTyped で合わせる。
     */
    public synchronized Res choose(long id, int n) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        Tcp t = chooser();
        if (t == null || n < 0 || n > 9) return Res.DOWN;
        if (route == Route.BT && modsOn()) {
            for (int k = 0; k < 2; k++) releaseMod(k);
            modMode[0] = modMode[1] = CTRL_OFF;
            fireMods();
        }
        return count(t.send("choose " + id + " " + n)) ? Res.OK : Res.DOWN;
    }

    /** 返事の画面を出してよいか（say を送れる道があり、サーバーが reply を言った）。 */
    public synchronized boolean canReply() {
        Tcp t = chooser();
        return t != null && t.replies();
    }

    /**
     * スマホで書いた文（Reply.sayLine の行）を PC へ。サーバーが確かめてカードの担当が打ち、訳（said）を返す。
     * Bluetooth の道では Ctrl・Shift を HID で離してから（choose と同じ・サーバーの字が Ctrl＋字にならない）。
     */
    public synchronized Res say(String line) {
        return say(line, false);
    }

    /**
     * back＝⚙「送った後の画面」が「前の会話へ戻す」。今のサーバーが sayback を言った時だけ行の後ろに b を付ける
     * （古いサーバーは4つ目を断って切る＝付けずに今のまま送る・見るのと送るのを同じ錠の中で）。
     */
    public synchronized Res say(String line, boolean back) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        Tcp t = chooser();
        if (t == null || !t.replies() || line == null || !line.startsWith("say ") || line.split(" ").length != 4) return Res.DOWN;
        if (route == Route.BT && modsOn()) {
            for (int k = 0; k < 2; k++) releaseMod(k);
            modMode[0] = modMode[1] = CTRL_OFF;
            fireMods();
        }
        return count(t.send(back && t.sayBack() ? line + " b" : line)) ? Res.OK : Res.DOWN;
    }

    /** 欄が空の「送る」を PC へ送れるか（今の道のサーバーが hint を言った）。言わない古いサーバーには送らない（断って切る）。 */
    public synchronized boolean canHint() {
        Tcp t = chooser();
        return t != null && t.hint();
    }

    /**
     * 欄が空の「送る」。PC の Claude のアプリの欄に出ている灰色の候補を
     * サーバーのカードの担当が入れて送る。id＝返事のパネルのカード（その会話・訳は said）・-1＝書くパネル（今前に出ている会話・訳は hinted）。
     * back＝送れた後に前の会話へ戻す（カードの時・サーバーが sayback を言った時だけ）。Bluetooth の道は say と同じく Ctrl・Shift を離してから。
     */
    public synchronized Res hint(long id, boolean back) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        Tcp t = chooser();
        if (t == null || !t.hint()) return Res.DOWN;
        if (route == Route.BT && modsOn()) {
            for (int k = 0; k < 2; k++) releaseMod(k);
            modMode[0] = modMode[1] = CTRL_OFF;
            fireMods();
        }
        return count(t.send(hintLine(id, back && id >= 0 && t.sayBack()))) ? Res.OK : Res.DOWN;
    }

    /** hint の行（id＜0 は「hint -」・back はカードの時だけ）。 */
    public static String hintLine(long id, boolean back) {
        return id < 0 ? "hint -" : "hint " + id + (back ? " b" : "");
    }

    /**
     * 読むだけのカード id を見た（on）・見たを戻す。今の道のサーバーが seen を言った時だけ送る（言わなければ DOWN＝スマホの中だけで隠す）。
     * 字を打たない（PC の入力でない）＝Bluetooth の Ctrl は触らない。
     */
    public synchronized Res seen(long id, boolean on) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        Tcp t = chooser();
        if (t == null || !t.replies() || !t.seen() || id < 0) return Res.DOWN;
        return count(t.send("seen " + id + " " + (on ? "1" : "0"))) ? Res.OK : Res.DOWN;
    }

    /**
     * 会話のパネルの行（sessions 1|0・watch <番号>|-・front <番号>）。今の道のサーバーが conv を言った時だけ（並べ替えの間は送らない・
     * Bluetooth の自前の道のサーバーは conv を言わない）。
     */
    public synchronized Res conv(String line) {
        Tcp t = chooser();
        // sessions は許す並び（0・1 はいつも・2〜4 はサーバーが言った時だけ＝古いサーバーは知らない数を断って切る）
        if (t == null || !t.conv() || line == null || !(line.equals("sessions 0") || line.equals("sessions 1")
                || line.equals("sessions 4") && t.nativeConv()
                || line.equals("sessions 5") && t.nativeConv() && t.nativeSay() && t.convSay()   // Codex へ送れるスマホ
                || line.equals("sessions 6") && t.nativeConv() && t.nativeSay() && t.convSay() && t.nativeNote()   // 取り消した知らせも
                || line.startsWith("watch ")
                || line.startsWith("front ") || line.startsWith("csay ") && t.convSay()
                || (line.equals("sessions 2") || line.startsWith("anew ")) && t.agents()
                || line.equals("agents") && (t.agents() || t.agentsReadOnly())
                || line.equals("sessions 3") && t.agents() && t.afiles()   // 印 f（エージェントの会話へもファイル）
                || line.startsWith("slash ") && t.slash() && t.convSay()   // 「/」の一覧（古いサーバーは断って切る＝送らない）
                        && (!line.startsWith("slash new:") || t.cliLive() && t.cliNew3())   // 新しい会話の一覧は clinew3 のサーバーだけ
                || line.startsWith("cmset ") && t.model() && t.convSay()   // モデル・エフォートを替える
                || line.startsWith("cmset2 ") && t.model() && t.cmAny() && t.convSay()   // どの AI の会話でも
                || line.startsWith("cmperm ") && t.model() && t.cmAny() && t.cmPerm() && t.convSay()   // 会話の途中で権限も替える
                || line.equals("usage") && t.usage()                       // 使用量
                || (line.equals("sessions 7") || line.startsWith("cli ") && !line.startsWith("cli opts ") && !line.startsWith("cli new2 ") && !line.startsWith("cli mkdir ")) && t.cliLive() && t.convSay()   // CLI の会話
                || line.startsWith("cli opts ") && t.cliLive() && t.convSay() && t.cliOpts()   // 選択肢の表（caps に cliopts が無いサーバーは知らない行を断って切る＝送らない）
                || line.startsWith("cli new2 ") && t.cliLive() && t.convSay() && t.cliNew2()   // 選んで始める（caps に clinew2）
                || line.startsWith("cli mkdir ") && t.cliLive() && t.convSay() && t.cliMkdir()   // 作業フォルダを作る（caps に climkdir が無いサーバーは知らない行を断って切る＝送らない）
                || line.equals("sessions 8") && t.cliLive() && t.cliAgy() && t.convSay()   // Antigravity CLI も
                || line.equals("sessions 9") && t.cliLive() && t.cliAgy() && t.cliAuth() && t.convSay()   // ログイン無しの CLI は灰色
                || line.equals("sessions 10") && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay()   // ログイン切れ（3/~）も
                || line.equals("sessions 11") && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay() && t.objs()   // 物の塊も（10 の全部を含む）
                || (line.equals("clisay 1") || line.equals("clisay 0")) && t.cliSay()   // 送れる印 b を言う（caps に clisay・0・1 以外はサーバーが切る＝送らない）
                || CliAll.valid(line) && t.cliAllSel()   // 一覧の CLI の会話の日数（cliallsel を言わないサーバーは知らない命令で切る＝送らない）
                || line.equals("smeta 1") && t.smeta()   // 会話ごとの素性（smeta を言わないサーバーは知らない命令で切る＝送らない）
                || Proj.isOrderCommand(line) && t.proj() && t.projo()   // 群の並べ替え（projo を言わないサーバーは知らない命令で切る＝送らない）
                || Proj.isPinCommand(line) && t.proj() && t.projPin()   // ピン留めの群（projpin を言わないサーバーは知らない命令で切る＝送らない）
                || Proj.isCommand(line) && t.proj()   // 手で分けるプロジェクト（proj を言わないサーバー・形の外の行は送らない＝サーバーは形の外を接続ごと断る）
                || (line.equals(Arch.CMD_ON) || Proj.isArchCommand(line)) && t.arch()   // 会話のアーカイブ（arch を言わないサーバーは知らない命令で切る・形の外の行は送らない）
                || line.equals("cliacp 1") && t.cliLive() && t.convSay() && t.cliAcp()   // 表の種類の CLI の会話も（cliacp を言わないサーバーは知らない命令で切る＝送らない）
                || line.equals(Caps.CMD_ON) && t.cliLive() && t.convSay() && t.cliCap()   // 種類ごとの表（clicap を言わないサーバーは知らない命令で切る＝送らない）
                || line.equals(Side.CMD_WIDE) && t.side() && t.ctxu()   // ctx の広い形（ctxu を言わないサーバーは知らない命令で切る＝送らない）
                || line.equals(Side.CMD_ON) && t.side()   // 会話のサイドバー（side を言わないサーバーは知らない命令で切る＝送らない）
                || line.startsWith("cmore ") && t.cmore()   // 会話の前の方（cmore を言わないサーバーは知らない命令で切る＝送らない）
                || (line.equals(SrvQ.CMD_ON) || line.startsWith("qdel ") || line.startsWith("qnow ") || line.startsWith("qgo ") || line.startsWith("qstop ")) && t.srvQ() && t.convSay()   // サーバーの預かり（srvq を言わないサーバーは知らない命令で切る＝送らない）
                || (Conv.isCliDlgLine(line) || Conv.isCliDlgMode(line)) && t.cliDlg() && t.convSay() && t.cliSay()   // 画面を閉じて送る（clidlg を言わないサーバーは知らない命令で切る＝送らない）
                || line.startsWith("cfwd ") && t.xfwd() && t.convSay()   // 会話の転送（xfwd を言わないサーバーは知らない命令で切る＝送らない）
                || (line.equals(Sug.viewLine(true)) || line.equals(Sug.viewLine(false)) || line.equals(Sug.viewLine(2)) && t.sugWhy()) && t.sug() && t.convSay()   // 入力欄の上の候補（sug を言わないサーバーは知らない命令で切る＝送らない）
                || line.startsWith("topen ") && t.topen()   // サーバー: PC のターミナルのウィンドウで開く（topen を言わないサーバーは知らない命令で切る＝送らない）
                || (line.equals("cbq 1") || line.equals("cbq 0")) && t.cbq() && t.conv()   // 作業中に送った発言の印（cbq を言わないサーバーは知らない命令で切る＝送らない）
                || (line.equals(Presence.CMD_ON) || line.equals(Presence.CMD_OFF)) && t.presence() && t.conv()   // 会話ごとのオンライン・オフライン（presence を言わないサーバーへは送らない）
                || line.startsWith(Alias.CAP + " ") && t.alias() && t.conv()   // 会話の呼び名（alias を言わないサーバーは知らない命令で切る＝送らない）
                || line.startsWith(KeepAlive.CAP + " ") && t.keepalive() && t.conv()   // 裏の会話の「自動で再起動」（keepalive を言わないサーバーは知らない命令で切る＝送らない）
                || (line.equals(Objs.CMD_FILE_ON) || line.equals(Objs.CMD_FILE_OFF)) && t.objs() && t.objFile()   // SendUserFile の汎用ファイル（objfile を言わないサーバーへは送らない）
                || (line.equals(Objs.CMD_PREVIEW_ON) || line.equals(Objs.CMD_PREVIEW_OFF)) && t.objs() && t.preview()   // プレビュー（preview を言わないサーバーへは送らない）
                || line.startsWith("oget ") && t.objs() && t.convSay()))   // 物の中身を取る（objs を言わないサーバーは知らない命令で切る＝送らない）
            return Res.DOWN;
        return count(t.send(line)) ? Res.OK : Res.DOWN;
    }

    /** 今の道のサーバーが CLI の会話を受ける（cli の行・sessions 7）。 */
    public synchronized boolean canCli() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay();
    }

    /** 今の道のサーバーが、新しい会話の選択肢の表（cli opts）を答え、cli new2 も受ける（caps に cliopts と clinew2 の両方）。 */
    public synchronized boolean canCliOpts() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliOpts() && t.cliNew2();
    }

    /** 今の道のサーバーが、ログインしていない CLI を知らせられる（sessions 9）。 */
    public synchronized boolean canCliAuth() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.cliAuth() && t.convSay();
    }

    /** 今の道のサーバーが、ログイン切れの CLI（3/~）も知らせられる（sessions 10）。 */
    public synchronized boolean canCliAuth2() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay();
    }

    /** 今の道が TLS（Wi-Fi または USB）かつサーバーが vouch を言った時だけ true（BLE は不可）。 */
    public synchronized boolean canVouch() {
        if (editing || (route != Route.WIFI && route != Route.USB)) return false;
        Tcp t = tcp(route);
        return t != null && t.up() && t.vouch();
    }

    /** canVouch に加え、サーバーがこのスマホを admin と言った（caps に vouchadm）。一括コピーで vouch を送る前の確かめ。 */
    public synchronized boolean canVouchAdm() {
        if (editing || (route != Route.WIFI && route != Route.USB)) return false;
        Tcp t = tcp(route);
        return t != null && t.up() && t.vouch() && t.vouchAdm();
    }

    /** 他端末一括連携の保証（vouch / vouchok 行）。TLS の道（Wi-Fi / USB）かつ vouch cap の時だけ送る。BT や非対応 PC へは Res.DOWN。 */
    public synchronized Res vouch(String line) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (route != Route.WIFI && route != Route.USB) return Res.DOWN;
        Tcp t = tcp(route);
        if (t == null || !t.up() || !t.vouch()
                || line == null || line.indexOf('\n') >= 0 || line.indexOf('\r') >= 0
                || !(line.startsWith("vouch ") || line.startsWith("vouchok ")))
            return Res.DOWN;
        return count(t.send(line)) ? Res.OK : Res.DOWN;
    }

    /** 今の道のサーバーが Antigravity CLI も出せる（sessions 8）。 */
    public synchronized boolean canCliAgy() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.convSay();
    }

    /** ファイルの行（fput・fdat・fend）を今の道へ。サーバーが files を言わない・道が無い＝DOWN（送らない）。 */
    public synchronized Res file(String line) {
        Tcp t = chooser();
        if (t == null || !t.files() || line == null || !(line.startsWith("fput ") || line.startsWith("fdat ") || line.startsWith("fend ")))
            return Res.DOWN;
        return count(t.send(line)) ? Res.OK : Res.DOWN;
    }

    /** 今の道のサーバーがファイルを受ける。 */
    public synchronized boolean canFiles() {
        Tcp t = chooser();
        return t != null && t.files() && t.convSay();
    }

    /** 今の道のサーバーの返事がまだ来ていない行の数（送る列の分も・道が無ければ -1）。 */
    public synchronized int fileQueue() {
        Tcp t = chooser();
        return t == null ? -1 : t.queued();
    }

    /** 今の道と接続の印（替わった・つなぎ直した＝サーバーは書きかけを捨てている＝送るのをやめる）。道が無ければ -1。 */
    public synchronized long fileConn() {
        Tcp t = chooser();
        return t == null ? -1 : ((long) System.identityHashCode(t) << 32) ^ (t.conn() & 0xffffffffL);
    }

    /**
     * 会話のパネルを出せない訳（出せる時は null）。
     * パネルの下の 1 行と logcat に出す＝次に出ない時に画面の字で切り分ける。
     */
    public synchronized String convWhy() {
        if (editing) return Msg.t("out.editing");
        Route r = route;
        if (r == null) return Msg.t("out.no_route");
        if (r == Route.BT) return Msg.t("out.bt");
        Tcp t = tcp(r);
        if (t == null || !t.up()) return Msg.t("out.not_up", "r", r == Route.USB ? "USB" : Msg.t("out.network"));
        if (!t.choices()) return Msg.t("out.waiting_choices");
        if (!t.conv()) return Msg.t("out.no_conv");
        return null;
    }

    /**
     * まだつないでいる途中か（道が決まっていない・接続が上がっていない・サーバーの caps が来ていない）。
     * 起動の最初のチャットは、この間「接続中…」で待つ（Bluetooth の道・チャットを言わないサーバー・並べ替えの間は途中ではない）。
     * 注: 「サーバーの caps が来た」の代用に t.choices()（caps の choices＝pc_remote.py の CAPS は 新しい版 choices を必ず含む）を使っている。
     * caps の到着そのものを見る口は Tcp に無いため。choices が来れば途中ではなくなり、その後は convWhy の「チャット画面機能を言わない」の側。
     * choices を言わない（古い版の）サーバーは途中のまま＝呼ぶ側（Front.gaveUp・PENDING_MAX_MS）が時間で打ち切る。
     * 道が無い（route == null）・接続が上がっていない・caps 待ちが長く続いても、この関数は true のまま＝時間の上限は呼ぶ側が持つ。
     */
    public synchronized boolean convPending() {
        if (editing) return false;
        Route r = route;
        if (r == null) return true;
        if (r == Route.BT) return false;
        Tcp t = tcp(r);
        return t == null || !t.up() || !t.choices();
    }

    /** 今の道のサーバーがエージェントの窓口を言う。 */
    public synchronized boolean canAgents() {
        Tcp t = chooser();
        return t != null && t.conv() && t.agents();
    }

    public synchronized boolean canScanAgents() {
        Tcp t = chooser();
        return t != null && t.conv() && (t.agents() || t.agentsReadOnly());
    }

    /** 今の道のサーバーが Codex 等の会話も一覧に並べる（sessions 4）。 */
    public synchronized boolean canNative() {
        Tcp t = chooser();
        return t != null && t.conv() && t.nativeConv();
    }

    /** 今の道のサーバーが Codex の会話へ送れる（sessions 5＝送れる会話の印 o を外す）。 */
    public synchronized boolean canNativeSay() {
        Tcp t = chooser();
        return t != null && t.conv() && t.nativeConv() && t.nativeSay() && t.convSay();
    }

    /** 今の道のサーバーが Codex の会話にも cm を送る（caps cxmodel）。 */
    public synchronized boolean canCxModel() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cxModel();
    }

    /** 今の道のサーバーが取り消した知らせも送る（sessions 6）。 */
    public synchronized boolean canNativeNote() {
        Tcp t = chooser();
        return t != null && t.conv() && t.nativeConv() && t.nativeSay() && t.convSay() && t.nativeNote();
    }

    /** 今の道のサーバーがエージェントの会話へもファイルを受ける（sessions 3・印 f）。 */
    public synchronized boolean canAgentFiles() {
        Tcp t = chooser();
        return t != null && t.conv() && t.agents() && t.afiles() && t.files() && t.convSay();
    }

    /** 今の道のサーバーが会話のパネルの「/」の一覧を出す（打てるサーバーだけ）。 */
    public synchronized boolean canSlash() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.slash();
    }

    /** 今の道のサーバーが、物の塊（sessions 11・co・oget）を出せる（sessions 10 の全部も要る）。 */
    public synchronized boolean canObjs() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay() && t.objs();
    }

    /** 今の道のサーバーが、SendUserFile の汎用ファイル（種類 f・objfile 1）を出せる。 */
    public synchronized boolean canObjFile() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay() && t.objs() && t.objFile();
    }

    /** 今の道のサーバーが、プレビュー（種類 w・preview 1）を出せる。 */
    public synchronized boolean canPreview() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.cliAgy() && t.cliAuth() && t.cliAuth2() && t.convSay() && t.objs() && t.preview();
    }

    /** 今の道のサーバーが、一覧に出す CLI の会話の日数を選べる（cliall <日数>）。 */
    public synchronized boolean canCliAllSel() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliAllSel();
    }

    /** 今の道のサーバーが、CLI の会話へ文字を送れる（csay）。 */
    public synchronized boolean canCliSay() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay();
    }

    /** 今の道のサーバーが、印 b の CLI の会話にも 📎（添付の行）と「/」（一覧にある名前）を送れる（clisay と clisay2）。 */
    public synchronized boolean canCliSay2() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay() && t.cliSay2();
    }

    /** 今の道のサーバーが、CLI の会話へ送る改行入りの文を受ける（clisay と clisaynl）。 */
    public synchronized boolean canCliSayNl() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay() && t.cliSayNl();
    }

    /** 改行を保ったまま打つサーバー＝各行の頭の / @ ! # の止めは 1 行目だけ（clisay・clisaynl と clisaynl2）。 */
    public synchronized boolean canCliSayNl2() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay() && t.cliSayNl() && t.cliSayNl2();
    }

    /** 今の道のサーバーが、印 b の CLI の会話（裏の会話）も cli stop で止められる（clisay と clistop）。 */
    public synchronized boolean canCliStop() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay() && t.cliStop();
    }

    /** caps permmark: 今の道のサーバーが、許可の答えの印を受ける。 */
    public synchronized boolean canPermMark() {
        Tcp t = chooser();
        return t != null && t.conv() && t.permMark();
    }

    /** 今の道のサーバーが、PC で開いている画面を閉じて預かりの文を送れる（clisay と clidlg）。 */
    public synchronized boolean canCliDlg() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliSay() && t.cliDlg();
    }

    /** 今の道のサーバーが、考え中の CLI の会話（印 l）へも送ってよいと言った（cliq）。 */
    public synchronized boolean canCliQ() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.cliQ();
    }

    /** サーバーの預かり: 今の道のサーバーが srvq を言った（srvq 1 を言えば作業中の文をサーバーが預かる）。 */
    public synchronized boolean canSrvQ() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.srvQ();
    }

    /** 今の道のサーバーが会話の転送（cfwd・cfwdd）を受ける（caps に xfwd）。 */
    public synchronized boolean canFwd() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.xfwd();
    }

    /** 今の道のサーバーが入力欄の上の候補（sugv・cli sug）を出す（caps に sug）。 */
    public synchronized boolean canSug() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.sug();
    }

    /** 今の道のサーバーが、候補が出ない訳（sugv 2・cli sgw）を出す（caps に sugw）。 */
    public synchronized boolean canSugWhy() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.sug() && t.sugWhy();
    }

    /** 今の道のサーバーが、AI の種類ごとの「できる事の表」（clicap 1・cap の行）を出せる。 */
    public synchronized boolean canCliCap() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliCap();
    }

    /** 今の道のサーバーが、表の種類の CLI の会話（cliacp 1・cli kinds の行）も出せる。 */
    public synchronized boolean canCliAcp() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliAcp();
    }

    /** 今の道のサーバーが、会話ごとの素性（smeta 1・sm の行）を出せる。 */
    public synchronized boolean canSmeta() {
        Tcp t = chooser();
        return t != null && t.conv() && t.smeta();
    }

    /** 今の道のサーバーが、手で分けるプロジェクト（proj 1・projs・pj・pjx・pa・projd の行）を出せる。 */
    public synchronized boolean canProj() {
        Tcp t = chooser();
        return t != null && t.conv() && t.proj();
    }

    /** 今の道のサーバーが、プロジェクトの群の手での並べ替え（proj <n> order …）を受ける。 */
    public synchronized boolean canProjo() {
        Tcp t = chooser();
        return t != null && t.conv() && t.proj() && t.projo();
    }

    /** 今の道のサーバーが、ピン留めの群（proj <n> pin|unpin …）を受ける（caps に projpin）。 */
    public synchronized boolean canProjPin() {
        Tcp t = chooser();
        return t != null && t.conv() && t.proj() && t.projPin();
    }

    /** 今の道のサーバーが、会話のアーカイブ（arch 1・archs・ar・arx・projd の行）を出せる。 */
    public synchronized boolean canArch() {
        Tcp t = chooser();
        return t != null && t.conv() && t.arch();
    }

    /** 今の道のサーバーが、会話のサイドバーの行（side 1・ctx・todo・term）を出せる。 */
    public synchronized boolean canSide() {
        Tcp t = chooser();
        return t != null && t.conv() && t.side();
    }

    /** 今の道のサーバーが、ctx の行の広い形（side 2）を送れる（caps に ctxu）。 */
    public synchronized boolean canCtxu() {
        Tcp t = chooser();
        return t != null && t.conv() && t.side() && t.ctxu();
    }

    /** サーバー: 今の道のサーバーが、会話を PC の画面のターミナルのウィンドウで開ける（topen・topened）。 */
    public synchronized boolean canTopen() {
        Tcp t = chooser();
        return t != null && t.conv() && t.topen();
    }

    /** 今の道のサーバーが、作業中に送った発言の印（cbq 1・cbq の行）を出せる。 */
    public synchronized boolean canCbq() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cbq();
    }

    /** 今の道のサーバーが、会話ごとのオンライン・オフライン（presence・pres の行）を出せる。 */
    public synchronized boolean canPresence() {
        Tcp t = chooser();
        return t != null && t.conv() && t.presence();
    }

    /** 今の道のサーバーが、会話の呼び名（alias 1・al の行・alias・aliasd）を受ける。 */
    public synchronized boolean canAlias() {
        Tcp t = chooser();
        return t != null && t.conv() && t.alias();
    }

    /** 今の道のサーバーが、裏の会話の「自動で再起動」（keepalive・kad）を受ける。 */
    public synchronized boolean canKeepAlive() {
        Tcp t = chooser();
        return t != null && t.conv() && t.keepalive();
    }

    /** 今の道のサーバーが、会話の前の方（cmore・cbo・cme）を読める。 */
    public synchronized boolean canMore() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cmore();
    }

    /** 今の道のサーバーが、CLI の会話にも「/」の一覧（slash）を返す（caps に slash と slash2）。 */
    public synchronized boolean canSlash2() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.slash() && t.slash2();
    }

    /** 今の道のサーバーが、Codex のアプリの会話（送れるカード）にも「/」の一覧を返す（caps に slash と slash3・サーバー）。 */
    public synchronized boolean canSlash3() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.slash() && t.slash3();
    }

    /** 今の道のサーバーが、新しい会話の画面の「/」の一覧（slash new:<種類>）と最初の文の「添付: 」の行を受ける（cli opts・cli new2・slash も要る・サーバー）。 */
    public synchronized boolean canCliNew3() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliOpts() && t.cliNew2() && t.slash() && t.cliNew3();
    }

    /** 今の道のサーバーが、新しい会話の作業フォルダを作る命令（cli mkdir）を受ける（caps に climkdir・CLI の会話を扱うサーバーだけ）。 */
    public synchronized boolean canCliMkdir() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliMkdir();
    }

    /** 今の道のサーバーが、Antigravity CLI の新しい会話のオーケストラ（/boost・/swarm）を受ける（cli opts・cli new2 も要る）。 */
    public synchronized boolean canAgyBoost() {
        Tcp t = chooser();
        return t != null && t.conv() && t.cliLive() && t.convSay() && t.cliOpts() && t.cliNew2() && t.cliAgy() && t.agyBoost();
    }

    /** 今の道のサーバーが見ている会話のモデル・エフォートを出し、替えられる。 */
    public synchronized boolean canModel() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.model();
    }

    /** 今の道のサーバーが会話ごとの替え方（cmt）を送り、cmset2 を受ける。 */
    public synchronized boolean canCmAny() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.model() && t.cmAny();
    }

    /** 今の道のサーバーが会話の途中の権限（cmp・cmperm）を言う。 */
    public synchronized boolean canCmPerm() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay() && t.model() && t.cmAny() && t.cmPerm();
    }

    /** 今の道のサーバーがターミナルを受ける（caps に term2＝この端末が PC の admin・TLS の道だけ）。 */
    public synchronized boolean canTerm() {
        Tcp t = chooser();
        return t != null && t.term2();
    }

    /** ターミナルの行（tnew・tin・tsize・tclose）。caps に term2 を言ったサーバーだけ（言わないサーバーへは送らない）。 */
    public synchronized Res term(String line) {
        Tcp t = chooser();
        if (t == null || !t.term2() || line == null
                || !(line.startsWith("tnew ") || line.startsWith("tin ") || line.startsWith("tsize ") || line.startsWith("tclose ")))
            return Res.DOWN;
        return count(t.send(line)) ? Res.OK : Res.DOWN;
    }

    /**
     * 今の道のサーバーが「PC の前のウィンドウが Claude のアプリ」と言っている（上の「文字」の欄の「/」・📎 を出す）。
     * Bluetooth の道（自前の道のサーバーは fg を言わない）・fg を言わない古いサーバー・並べ替えの間は偽。
     */
    public synchronized boolean claudeFront() {
        Tcp t = chooser();
        return t != null && route != Route.BT && t.claudeFront();
    }

    /**
     * 前のウィンドウが Claude のアプリの時だけ打つ字（上の欄の「/」・📎 から・「text <b64> c」）。サーバーは打つ直前に前のウィンドウを見て、
     * 違えば打たずに fgno を返す。Bluetooth の道・fg を言わないサーバー（c を知らない）・今 Claude と言っていない時は送らない＝DOWN。
     * Ctrl・Shift が入っている時は MODS（全文が Ctrl＋字になる）。改行はサーバーが Claude のウィンドウの改行（Shift＋Enter）で打つ。
     */
    public synchronized Res textClaude(String s) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (route == null || route == Route.BT) return Res.DOWN;
        Tcp t = tcp(route);
        if (t == null || !t.up() || !t.claudeFront()) return Res.DOWN;
        if (modsOn()) return Res.MODS;
        String cmd = usePaste && t.paste() ? Proto.paste(s) : Proto.text(s);
        if (cmd == null) return Res.DOWN;
        return line(cmd + " c") ? Res.OK : Res.DOWN;
    }

    /** 今の道のサーバーが使用量を答える。 */
    public synchronized boolean canUsage() {
        Tcp t = chooser();
        return t != null && t.conv() && (t.usage2() || t.usage());
    }

    public synchronized Res askUsage() {
        Tcp t = chooser();
        if (t == null || !t.conv() || !(t.usage2() || t.usage())) return Res.DOWN;
        return count(t.send(t.usage2() ? "usage2" : "usage")) ? Res.OK : Res.DOWN;
    }

    /** 今の道のサーバーが会話のパネルから打てる（csay）。 */
    public synchronized boolean canConvSay() {
        Tcp t = chooser();
        return t != null && t.conv() && t.convSay();
    }

    /** 今の道のサーバーが会話のパネルを出せる。 */
    public synchronized boolean canConv() {
        Tcp t = chooser();
        return t != null && t.conv();
    }

    /** 今の道のサーバーが seen を受ける（見たカードを全部のスマホから外せる）。 */
    public synchronized boolean canSeen() {
        Tcp t = chooser();
        return t != null && t.replies() && t.seen();
    }

    /** 今の道のサーバー（Bluetooth なら自前の道）で、zoom を受け・映している別の端末がある時だけ真。 */
    private Tcp peerLink() {
        Route r = route;
        if (r == null || editing) return null;
        Tcp t = r == Route.BT ? side : tcp(r);
        return t != null && t.up() && t.zoomLink() && t.peers() > 0 ? t : null;
    }

    /** パッドの2本指を拡大として映している別の端末へ渡してよいか（Gesture.pinchOn）。 */
    public synchronized boolean peerZoom() {
        return peerLink() != null;
    }

    /** 「zoom <千分率>」の行（Screen.ZoomAcc）をサーバーへ。渡す相手がいなければ送らない。 */
    public synchronized Res zoomPeer(String line) {
        Res g = gate();
        if (g != Res.OK) return g;
        Tcp t = peerLink();
        if (t == null || line == null || Screen.zoomArg("zoom", line.startsWith("zoom ") ? line.substring(5) : null) < 0) return Res.DOWN;
        return count(t.send(line)) ? Res.OK : Res.DOWN;
    }

    /** サーバーが選択肢を打った（answer ok）＝サーバーは打つ前に Ctrl・Shift を離している＝スマホの段も切に・押していた印を下ろす。 */
    public synchronized void choiceTyped() {
        if (route != Route.BT) dropCtrl();
    }

    // ---- 送る口（ここだけが Tcp・Bt を呼ぶ）

    private boolean line(String cmd) {
        Route r = route;
        if (editing || r == null || r == Route.BT) return false;
        return count(tcp(r).send(cmd));
    }

    private boolean rep(int id, byte[] data) {
        if (editing || route != Route.BT) return false;
        return count(bt.report(id, data));
    }

    private boolean inFlight;   // 送り担当が錠の外で sendReport を呼んでいる
    static final long SEND_WAIT_MS = 2000;

    /**
     * 送る操作の**入口**で（this の錠を持って）呼ぶ: 送り担当の送りが終わるまで待つ（wait で錠は手放す＝送り担当が終わりを書ける）。
     * inFlight を立てられるのは錠を持った送り担当だけ＝入口で一度待てば、その操作の中で錠を手放すことは無い
     * （確かめてから送るまでに状態を変えられない）。sendReport が固まっても SEND_WAIT_MS で諦める（画面が止まらない）。
     */
    private void awaitSend() {
        if (stuck) return;   // 一度時間切れになったら、送り担当が戻るまで待たない（毎回2秒止まらない）
        boolean intr = false;
        long until = System.nanoTime() + SEND_WAIT_MS * 1000000L;
        while (inFlight) {
            long left = (until - System.nanoTime()) / 1000000L;
            if (left <= 0) {
                stuck = true;
                break;
            }
            try {
                wait(left);
            } catch (InterruptedException e) {
                intr = true;
            }
        }
        if (intr) Thread.currentThread().interrupt();
    }

    private boolean stuck;   // 送り担当の sendReport が SEND_WAIT_MS 返らない（戻ったら下ろす）

    private Res gateSend() {
        awaitSend();
        return gate();
    }

    private synchronized boolean count(boolean ok) {
        if (ok) sent++;
        else failed++;
        return ok;
    }

    /** {送った数, 断られた数}（始めからの合計・⚙ が1秒ごとの差を出す）。USB・Wi-Fi は命令の行と動きの呼び数（動きは Link がまとめる前）。 */
    public synchronized long[] stats() {
        return new long[]{sent, failed};
    }

    // ---- Bluetooth の動きをためて送る（送り担当）

    private boolean hasPending() {
        return pendX != 0 || pendY != 0 || pendW != 0 || pendP != 0;
    }

    private void addPending(int dx, int dy, int w, int p) {
        boolean was = hasPending();
        pendX += dx;
        pendY += dy;
        pendW += w;
        pendP += p;
        if (!was && hasPending()) notifyAll();   // 寝ている送り担当を起こす（止まっていた後の最初の動きは待たずに出る）
    }

    private void dropPending() {
        pendX = pendY = pendW = pendP = 0;
    }

    /** ためた物を報告に分ける（1つの報告は各軸 −127〜127・溜まりが大きい時は幾つかに分けて全部出す＝離した後に滑り続けない）。 */
    private List<byte[]> takePending() {
        return takePending(Integer.MAX_VALUE);
    }

    /** max 個まで（残りは次の回へ持ち越す＝詰まった後に報告の列を長くしない・1.4）。 */
    private List<byte[]> takePending(int max) {
        List<byte[]> out = new java.util.ArrayList<>();
        while (hasPending() && out.size() < max) {
            int sx = Hid.clamp(pendX), sy = Hid.clamp(pendY), sw = Hid.clamp(pendW), sp = Hid.clamp(pendP);
            pendX -= sx;
            pendY -= sy;
            pendW -= sw;
            pendP -= sp;
            out.add(Hid.mouse(buttons, sx, sy, sw, sp));
        }
        return out;
    }

    /**
     * ためた動きを送る。送った報告の数。送り担当が PERIOD_MS ごとに呼ぶ。
     * **sendReport は this の錠の外で呼ぶ**（画面の thread の move が binder を待たない）。
     * その間 inFlight を立て、ボタン等の報告（rep）は終わるのを待つ＝順番は崩れない。断られた分は持ち越さない（遅れて跳ねない）。
     */
    public int flushBt() {
        List<byte[]> reps;
        boolean empty;
        byte[] frame = null;
        synchronized (this) {
            awaitSend();
            if (editing || route != Route.BT) {
                dropPending();
                if (ptp != null && ptp.active()) {   // 送れない＝枠を空けるだけ（後で Windows の知らない指の Tip 0 を出さない）
                    ptp.clear();
                    ptp.frame(clock.now());
                }
                return 0;
            }
            if (ptp != null && ptp.active() && clock.now() - ptpAt > TOUCH_MAX_MS) ptp.clear();   // 1.8: 離れを取りこぼした指は Tip 0 で離す
            if (ptp != null && ptp.active()) frame = ptpActive() ? ptp.frame(clock.now()) : null;   // 1.7: パネルの指をそのまま
            if (ptp != null && !ptpActive() && ptp.active()) ptp.frame(clock.now());               // 使わなくなった＝空ける
            if (hasPending()) {
                reps = takePending(maxPerFlush());
                empty = false;
            } else if (frame != null) {
                reps = new java.util.ArrayList<>();   // 指の報告が「起こしておく」を兼ねる
                empty = false;
            } else if (awake()) {
                empty = true;
                reps = new java.util.ArrayList<>();   // 指を置いている間は動きが無くても空の報告＝つなぎを起こしておく（1.4）
                reps.add(Hid.mouse(buttons, 0, 0, 0));
                idle++;
            } else {
                return 0;
            }
            inFlight = true;
        }
        int ok = 0;
        long t0 = nanos.now();
        int total = reps.size() + (frame != null ? 1 : 0);
        try {
            if (frame != null && bt.report(Ptp.ID_INPUT, frame)) ok++;
            for (byte[] r : reps) if (bt.report(Hid.MOUSE, r)) ok++;
        } catch (RuntimeException e) {
            // 送れなかった分は数えるだけ
        } finally {
            long ms = (nanos.now() - t0) / 1000000L;
            synchronized (this) {
                if (!empty) sent += ok;   // 「送った N／秒」は動きの報告だけ（空の報告は idle に数える＝目安が崩れない）
                failed += total - ok;
                if (ms >= STALL_MS) {   // 詰まり（sendReport が 30ms 以上返らない）を数える＝⚙ の詳しくに出す
                    stalls++;
                    stallAt[stallN++ % stallAt.length] = clock.now();
                }
                maxSendMs = Math.max(maxSendMs, ms);
                inFlight = false;
                stuck = false;
                notifyAll();
            }
        }
        return total;
    }

    // ---- 1.7: Windows の高精度タッチパッドとして（パネルの指をそのまま流す）

    private Ptp ptp;
    private volatile boolean ptpWanted;
    private long ptpAt;   // 最後に指を受けた時刻（TOUCH_MAX_MS 何も来なければ指を全部離す＝取りこぼしの安全網・1.8）

    /** タッチパッドの指を、送らずに空ける（切れた時）。 */
    private void dropPtp() {
        if (ptp != null && ptp.active()) {
            ptp.clear();
            ptp.frame(clock.now());
        }
    }

    /** BtHid の Ptp（Windows が書いた Input Mode を持つ）と、⚙「PC のタッチパッドとして動く」。 */
    public synchronized void setPtp(Ptp p, boolean wanted) {
        ptp = p;
        ptpWanted = wanted;
        if (p != null && !ptpActive()) p.clear();
        notifyAll();
    }

    /** 今、パネルの指をそのまま送るか（⚙ が入・Windows が Input Mode 3 を書いた・Bluetooth の道・並べ替えでない）。 */
    public synchronized boolean ptpActive() {
        return ptp != null && ptpWanted && ptp.ptpMode() && route == Route.BT && !editing;
    }

    /** パネルに乗っている指の全部（{pointerId, x, y}・0.05mm）。ptpActive の時だけ受ける。 */
    public synchronized Res touches(int[][] snap) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (!ptpActive()) return Res.DOWN;
        // タッチパッドの指にも Ctrl（指を離すまで）。2本からだけ＝1本でカーソルを動かしただけでは「1回」を使わない
        if (modsOn() && snap.length >= 2) {
            awaitSend();
            pressCtrl();
        }
        ptp.update(snap);
        ptpAt = clock.now();
        notifyAll();   // 送り担当を起こす
        return Res.OK;
    }

    // ---- 1.4: つなぎを起こしておく・送る間隔・詰まりの数え

    /** 8ms の時の1回に送る報告の上限（各軸 127×2＝254 カウント/回＝約 3 万カウント/秒＝指より十分速い）。残りは次の回。 */
    public static final int MAX_PER_FLUSH = 2;

    /**
     * 間隔に比例させる（16ms なら4つ）＝16ms でも 8ms と同じ秒あたりの量まで出せる（溜まりが伸び、離した後に滑らない）。
     * 4ms は下限の2つ＝秒あたりは 8ms の倍まで出せる（少ない方へは絞らない・注記を直した）。
     */
    int maxPerFlush() {
        return (int) Math.max(MAX_PER_FLUSH, MAX_PER_FLUSH * period / PERIOD_MS);
    }
    /**
     * これだけ sendReport が返らなければ「詰まり」。★sendReport はスマホの Bluetooth の列に積むだけで電波で届くのを待たない（推測）＝
     * これは**スマホの中の送りの詰まり**。カーソルが止まる現象そのものは PC 側の measure_cursor.py で測る。
     */
    public static final long STALL_MS = 30;
    /** 指を離した後も起こしておく長さ。 */
    public static final long AWAKE_AFTER_MS = 1000;
    public static final long[] PERIODS = {4, 8, 16};

    /** ns の時計（試験は差し替え）。 */
    public interface Nanos {
        long now();
    }

    private Nanos nanos = new Nanos() {
        public long now() {
            return System.nanoTime();
        }
    };
    private volatile long period = PERIOD_MS;
    private boolean keepAwake = true, touching;
    private long touchUntil;
    private long stalls, idle, maxSendMs;
    private final long[] stallAt = new long[1024];   // 直近1分の数え（4ms で毎回詰まっても 1 分ぶん入る）
    private int stallN;

    public void setNanos(Nanos n) {
        nanos = n;
    }

    /** 送る間隔（4・8・16ms のどれか・ほかは 8）。 */
    public void setPeriod(long ms) {
        period = ms == 4 || ms == 16 ? ms : PERIOD_MS;
    }

    public long period() {
        return period;
    }

    public synchronized void setKeepAwake(boolean on) {
        keepAwake = on;
        notifyAll();
    }

    public synchronized boolean keepAwake() {
        return keepAwake;
    }

    /** 触るパネルに指が乗った（true）・全部離れた（false）。乗っている間と離して AWAKE_AFTER_MS は空の報告で起こしておく。 */
    public synchronized void touch(boolean down) {
        if (!down && onceDown()) {   // 1回の Ctrl は指を離した時に離す（溜めた動きを出してから）
            awaitSend();
            if (ptp != null && ptp.active() && ptpActive()) {   // タッチパッドの指の離れを先に届ける
                ptp.clear();
                byte[] f = ptp.frame(clock.now());
                if (f != null) repUp(Ptp.ID_INPUT, f);
            }
            ctrlDone();
        }
        touching = down;
        if (down) touchAt = clock.now();
        if (!down) touchUntil = clock.now() + AWAKE_AFTER_MS;
        if (down) notifyAll();   // 寝ている送り担当を起こす
    }

    /** 指の離れを取りこぼしても、これより長くは「乗っている」としない（空の報告が裏で止まらなくなるのを防ぐ）。 */
    public static final long TOUCH_MAX_MS = 30000;
    private long touchAt;

    /**
     * 画面が出ていて指がまだ乗っている（動かさずに止めている）と、画面の 1 秒ごとの見回りが知らせる。
     * Android は指が止まっていると事象を出さない＝これが無いと 30 秒で「離した」扱いになり、叩いて引く途中や「起こしておく」が切れる。
     * 画面を離れると見回りも止まる＝取りこぼした時は 30 秒の安全網が効く。snap＝タッチパッドとして動いている時の今の指（null＝パネルの指ではない）。
     */
    public synchronized void stillTouching(int[][] snap) {
        long now = clock.now();
        if (touching) touchAt = now;
        if (snap != null && snap.length > 0 && ptp != null && ptp.active() && ptpActive()) ptpAt = now;
    }

    /** 指の印を下ろす（全部離す・道が変わる・切れた時）。 */
    private void dropTouch() {
        touching = false;
        touchUntil = 0;
    }

    /** 今、空の報告で起こしておくか。 */
    private boolean awake() {
        long now = clock.now();
        if (touching && now - touchAt > TOUCH_MAX_MS) touching = false;   // 離れを取りこぼした＝上限で下ろす
        return keepAwake && route == Route.BT && !editing && (touching || now < touchUntil);
    }

    /** {詰まりの合計, 直近 60 秒の詰まり, 一番長かった sendReport の ms, 空の報告の数}。 */
    public synchronized long[] stalls() {
        long now = clock.now(), recent = 0;
        for (int i = 0; i < Math.min(stallN, stallAt.length); i++) if (now - stallAt[i] <= 60000) recent++;
        return new long[]{stalls, recent, maxSendMs, idle};
    }

    /** ボタンの前に、ためた動きを全部出す（this の錠の中・順番を崩さない）。 */
    private void flushAll() {
        if (route == Route.BT && !editing && hasPending()) {
            for (byte[] r : takePending()) rep(Hid.MOUSE, r);
        }
        dropPending();
    }

    /** 送り担当: ためた動きが無ければ寝る（動きが来たら起きる・maxMs で一度起きる）。 */
    public synchronized void awaitPending(long maxMs) throws InterruptedException {
        if (!hasPending() && !awake() && !(ptp != null && ptp.active())) wait(maxMs);
    }

    /** 離す報告は断られたら送り直す（以前の5）。それでも通らなければ「汚れ」を立て、tick で全部離すを通るまで送り直す。 */
    private boolean repUp(int id, byte[] data) {
        for (int i = 0; i < RETRY; i++) if (rep(id, data)) return true;
        if (route == Route.BT && !editing) dirty = true;
        return false;
    }

    /**
     * 汚れの送り直しの1通（this の錠の中）。PC が通知を入れていない報告は送らない（断られた数を毎秒増やさない）＝
     * つながって MUTE_GRACE_MS 過ぎたら通った扱い（その間は通っていない扱いで待つ＝つないだ直後に Windows が後から入れる分は送る）。
     */
    private boolean resend(int id, byte[] data) {
        if (bt.muted(id)) return clock.now() - btUpAt >= MUTE_GRACE_MS;
        return rep(id, data);
    }

    private boolean dirty;   // Bluetooth で離す報告が通らなかった（押されたまま残っているかもしれない）
    // Bluetooth のつながりの縁を見る（btSeen＝-1 まだ見ていない・0 切れ・1 つながり）。切れて戻った＝btBack
    // （PC に押したまま・Ctrl が残っているかもしれない＝道が Bluetooth の時に離す報告を送り直す）。btUpAt＝戻った時刻
    private int btSeen = -1;
    private boolean btBack;
    private long btUpAt = Long.MIN_VALUE / 2;

    public synchronized boolean dirty() {
        return dirty;
    }

    private Res gate() {
        if (editing) return Res.EDITING;
        return ready() ? Res.OK : Res.DOWN;
    }

    // ---- 操作

    public synchronized Res move(int dx, int dy) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (route == Route.BT) {
            addPending(dx, dy, 0, 0);
            lastMove = clock.now();
        } else {
            tcp(route).move(dx, dy);
            sent++;
        }
        return Res.OK;
    }

    public synchronized Res wheel(int n) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        pressCtrl();   // Ctrl＋ホイール（▲▼＝1回で離す）
        Res r;
        if (route == Route.BT) {
            addPending(0, 0, n * bt.mult()[0], 0);   // 段→今の倍率の単位（Windows が倍率 8 を書いた後も ▲▼ は1段＝8）
            r = Res.OK;
        } else {
            r = line("wheel " + Math.max(-20, Math.min(20, n))) ? Res.OK : Res.DOWN;
        }
        ctrlDone();   // 溜めた動きを出してから離す
        return r;
    }

    /** 横スクロール（+ で右）。USB・Wi-Fi は hwheel 命令・Bluetooth はマウスの報告の AC Pan。 */
    public synchronized Res hwheel(int n) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (route == Route.BT) {
            addPending(0, 0, 0, n * bt.mult()[1]);
            return Res.OK;
        }
        return line("hwheel " + Math.max(-20, Math.min(20, n))) ? Res.OK : Res.DOWN;
    }

    /** 細かいスクロールの単位（1段＝120・Windows の WHEEL_DELTA と同じ）。 */
    public static final int FINE = 120;
    public static final int MAX_FINE = 20 * FINE;
    private int fineV, fineH;   // まだ送っていない端数（単位 1/120 段）

    /**
     * 細かいスクロール（1.5・2本指と惰性・帯）。v＝縦（+ で上）・h＝横（+ で右）、単位は 1/120 段。
     * USB・Wi-Fi: サーバーが caps wheelf を言っていれば wheelf/hwheelf でそのまま、古いサーバーなら溜めて 120 ごとに wheel/hwheel（段）。
     * Bluetooth: Windows が倍率を書いていれば 1単位＝120/倍率 で、書いていなければ溜めて 1段ずつ。端数は次へ持ち越す（捨てない）。
     */
    public synchronized Res scrollFine(int v, int h) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (modsOn()) {   // Ctrl＋2本指・帯＝拡大縮小（1回の Ctrl は指を離すまで）
            awaitSend();
            pressCtrl();
        }
        if ((long) fineV * v < 0) fineV = 0;   // 向きが変わったら前の端数は捨てる（逆向きの最初の1段が出ない）
        if ((long) fineH * h < 0) fineH = 0;
        fineV += v;
        fineH += h;
        if (route == Route.BT) {
            int[] m = bt.mult();
            int perV = FINE / m[0], perH = FINE / m[1];
            int cv = fineV / perV, ch = fineH / perH;   // 0 へ向けて切る＝向きが変わっても端数が溜まり続けない
            fineV -= cv * perV;
            fineH -= ch * perH;
            if (cv != 0 || ch != 0) addPending(0, 0, cv, ch);
            return Res.OK;
        }
        Tcp t = tcp(route);
        if (t.fine()) {
            int cv = fineV, ch = fineH;   // 2400 を超えても捨てない（Link が 2400 ずつ行に分ける）
            fineV = fineH = 0;
            if (cv != 0 || ch != 0) {
                t.wheelFine(cv, ch);   // Link は動きと同じ入れ物で足し合わせる＝詰まっても行が溜まらない
                sent++;
            }
            return Res.OK;
        }
        int cv = Math.max(-20, Math.min(20, fineV / FINE)), ch = Math.max(-20, Math.min(20, fineH / FINE));   // 古いサーバー: 1回 20 段まで
        fineV -= cv * FINE;   // 超えた分は持ち越す（捨てない）
        fineH -= ch * FINE;
        fineV = Math.max(-MAX_FINE, Math.min(MAX_FINE, fineV));   // 持ち越しは 20 段まで（際限なく溜めない）
        fineH = Math.max(-MAX_FINE, Math.min(MAX_FINE, fineH));
        boolean ok = true;
        if (cv != 0) ok = line("wheel " + cv);
        if (ch != 0) ok &= line("hwheel " + ch);
        return ok ? Res.OK : Res.DOWN;
    }

    private static int bit(char b) {
        return b == 'r' ? Hid.BTN_R : Hid.BTN_L;
    }

    // ---- Ctrl
    // 押すたびに 切 → 1回（次のキー・クリック・スクロール1回に付く）→ 固定 → 切。
    // Bluetooth はキーボードの報告の修飾（Left Ctrl）で押したままにする＝報告の形は変えない。USB・Wi-Fi はサーバーの「mod ctrl 1/0」（caps に mod のあるサーバーだけ）。
    // 全部離す（道の切り替え・画面を離れる・並べ替え）・切れた・サーバーが時間切れで離した時は、切に戻して離す。

    public static final int CTRL_OFF = 0, CTRL_ONCE = 1, CTRL_LOCK = 2;
    /** Shift も Ctrl と同じ形。番号＝下の並びの位置。 */
    public static final int MOD_CTRL = 0, MOD_SHIFT = 1;
    private static final String[] MOD_NAME = {"ctrl", "shift"};
    private static final int[] MOD_BIT = {Hid.MOD_CTRL, Hid.MOD_SHIFT};

    public interface ModListener {
        void mods(int ctrl, int shift);
    }

    private final int[] modMode = new int[2];
    private final boolean[] modDown = new boolean[2];   // 今の道で押している
    private final int[] modConn = new int[2];           // 押した時の接続（USB・Wi-Fi）
    private volatile ModListener modListener;

    public void setModListener(ModListener l) {
        modListener = l;
    }

    public synchronized int mod(int k) {
        return modMode[k];
    }

    public int ctrl() {
        return mod(MOD_CTRL);
    }

    public int shift() {
        return mod(MOD_SHIFT);
    }

    public Res setCtrl(int mode) {
        return setMod(MOD_CTRL, mode);
    }

    public Res setShift(int mode) {
        return setMod(MOD_SHIFT, mode);
    }

    /** 修飾の段を決める。USB・Wi-Fi でサーバーが古い（mod を言わない）時は DOWN。 */
    public synchronized Res setMod(int k, int mode) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (mode != CTRL_OFF && route != Route.BT && !tcp(route).mods()) return Res.DOWN;
        // 以前のサーバーは mod を言うが shift を断って接続を切る＝shift を言うサーバーだけ
        if (mode != CTRL_OFF && k == MOD_SHIFT && route != Route.BT && !tcp(route).shiftOk()) return Res.DOWN;
        if (mode == CTRL_OFF) releaseMod(k);
        modMode[k] = mode;
        fireMods();
        return Res.OK;
    }

    private void fireMods() {
        ModListener l = modListener;
        if (l != null) l.mods(modMode[0], modMode[1]);
    }

    private boolean modsOn() {
        return modMode[0] != CTRL_OFF || modMode[1] != CTRL_OFF;
    }

    private boolean modsDown() {
        return modDown[0] || modDown[1];
    }

    /** 1回の修飾を押している（使い終わりに離す物がある）。 */
    private boolean onceDown() {
        for (int k = 0; k < 2; k++) if (modMode[k] == CTRL_ONCE && modDown[k]) return true;
        return false;
    }

    /** 今の Bluetooth のキーボードの報告に付ける修飾（押している Ctrl・Shift）。 */
    private int kmod() {
        if (route != Route.BT) return 0;
        int m = 0;
        for (int k = 0; k < 2; k++) if (modDown[k]) m |= MOD_BIT[k];
        return m;
    }

    private void pressCtrl() {   // 段が入の修飾を全部押す（名前は以前のまま）
        for (int k = 0; k < 2; k++) {
            if (modDown[k] && route != Route.BT && route != null && tcp(route).conn() != modConn[k]) modDown[k] = false;   // つなぎ直した＝押し直す
            if (modDown[k] || modMode[k] == CTRL_OFF) continue;
            if (route == Route.BT) {
                modDown[k] = true;
                if (!rep(Hid.KEYBOARD, Hid.keyboard(kmod(), 0))) modDown[k] = false;
            } else if (route != null) {
                modConn[k] = tcp(route).conn();
                modDown[k] = line("mod " + MOD_NAME[k] + " 1");
            }
        }
    }

    private void releaseMod(int k) {
        if (!modDown[k]) return;
        modDown[k] = false;
        if (route == Route.BT) repUp(Hid.KEYBOARD, Hid.keyboard(kmod(), 0));   // ほかの修飾は残す
        else if (route != null) line("mod " + MOD_NAME[k] + " 0");
    }

    /** 1回だけの修飾を使い終えた（キー・クリック・指を離した）。 */
    private void ctrlDone() {
        boolean any = false;
        for (int k = 0; k < 2; k++) {
            if (modMode[k] != CTRL_ONCE) continue;
            if (!any) flushAll();
            any = true;
            releaseMod(k);
            modMode[k] = CTRL_OFF;
        }
        if (any) fireMods();
    }

    /** 道・画面が変わった時: 切に戻す（押していれば離すのは呼ぶ側の全部離す／切れた時は PC が離している）。 */
    private void dropCtrl() {
        modDown[0] = modDown[1] = false;
        if (modsOn()) {
            modMode[0] = modMode[1] = CTRL_OFF;
            fireMods();
        }
    }

    /** クリック（押したままの最中の左は離すだけ＝サーバーと同じ）。 */
    public synchronized Res click(char b) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        pressCtrl();   // Ctrl＋クリック
        Res r = click0(b);
        ctrlDone();
        return r;
    }

    private Res click0(char b) {
        if (route == Route.BT) {
            flushAll();
            int m = bit(b);
            if ((buttons & m) != 0) {
                buttons &= ~m;
                repUp(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0));
            } else {
                rep(Hid.MOUSE, Hid.mouse(buttons | m, 0, 0, 0));
                repUp(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0));
            }
            if (b == 'l') holding = false;
            return Res.OK;
        }
        if (!line("click " + b)) return Res.DOWN;
        if (b == 'l') holding = false;
        return Res.OK;
    }

    /**
     * 映した画像の番号 fid の上の (x, y) をクリック（PC が絶対の位置に直して押す）。USB・Wi-Fi でサーバーが screen を言った時だけ
     * （Bluetooth の道は絶対の位置に置けない＝DOWN）。Ctrl・Shift の1回は click と同じく付けて使い終える。押したままの最中の左は離すだけ。
     */
    public synchronized Res screenTap(long fid, int x, int y, char b) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        Route r = route;
        if (r == null || r == Route.BT || !tcp(r).screen() || x < 0 || y < 0) return Res.DOWN;
        if (b == 'm') return line(Screen.tap(fid, x, y, 'm')) ? Res.OK : Res.DOWN;   // 動かすだけ（Ctrl の1回・押したままは触らない）
        pressCtrl();
        boolean ok = line(Screen.tap(fid, x, y, b));
        if (ok && b != 'r') holding = false;
        ctrlDone();
        return ok ? Res.OK : Res.DOWN;
    }

    /** 押したまま（左）。 */
    public synchronized Res down() {
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (route == Route.BT) {
            flushAll();
            buttons |= Hid.BTN_L;
            if (!rep(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0))) {
                buttons &= ~Hid.BTN_L;
                repUp(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0));
                return Res.DOWN;
            }
            lastMove = clock.now();
        } else if (!line("down l")) {
            return Res.DOWN;
        }
        holding = true;
        return Res.OK;
    }

    public synchronized Res up() {
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (route == Route.BT) {
            flushAll();
            buttons &= ~Hid.BTN_L;
            repUp(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0));
        } else if (!line("up l")) {
            return Res.DOWN;
        }
        holding = false;
        return Res.OK;
    }

    /**
     * 話し言葉・鍵盤の改行。USB・Wi-Fi でサーバーが caps nl を言えば key nl（PC の前のウィンドウが Claude なら
     * Shift＋Enter＝送らずに改行・ほかのウィンドウは Enter）。Bluetooth・古いサーバーは今まで通り Enter。送るボタンは key("enter") のまま。
     */
    public synchronized Res newline() {
        if (route != Route.BT && tcp(route) != null && tcp(route).nlOk()) return key("nl");
        return key("enter");
    }

    /** 今の道で「直してほしい」を送れるか（USB・Wi-Fi でサーバーが caps fb を言った時だけ）。 */
    public synchronized boolean fbOk() {
        return route != null && route != Route.BT && tcp(route) != null && tcp(route).fbOk();
    }

    /** 直してほしい（⚙ の一言・サーバーが PC のフォルダの feedback.jsonl に溜める）。送れない・形が違えば DOWN。 */
    public synchronized Res feedback(String s) {
        String c = Proto.fb(s);
        if (c == null || !fbOk()) return Res.DOWN;
        Res g = gateSend();
        if (g != Res.OK) return g;
        return line(c) ? Res.OK : Res.DOWN;
    }

    public synchronized Res key(String name) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        pressCtrl();   // Ctrl＋キー
        Res r;
        if (route == Route.BT && viaSide()) {   // 自前の道で送った字の後ろに並ぶ（HID で先回りしない）
            r = count(side.send("key " + name)) ? Res.OK : Res.DOWN;
        } else if (route == Route.BT) {
            int c = Hid.namedKey(name);
            if (c < 0) {
                r = Res.DOWN;
            } else {
                rep(Hid.KEYBOARD, Hid.keyboard((c >> 8) | kmod(), c & 0xFF));
                repUp(Hid.KEYBOARD, Hid.keyboard(kmod(), 0));   // Ctrl を押している間は Ctrl だけ残す
                r = Res.OK;
            }
        } else {
            r = line("key " + name) ? Res.OK : Res.DOWN;
        }
        ctrlDone();
        return r;
    }

    /**
     * Ctrl＋Enter を1回。
     * Ctrl・Shift の段（1回・固定）は変えない（Ctrl を押していなければ前後で押して離す・押していればそのまま）。
     * Bluetooth は文字と同じ列（runner）に並べる＝前に頼んだ字を打ち終えてから出る（key は列を待たない）。
     * USB・Wi-Fi はサーバーの「mod ctrl 1」「key enter」「mod ctrl 0」（ある命令）で挟む＝PC のサーバーは変えない（命令の列で字の後ろに並ぶ）。
     * mod を言わない古いサーバーでは DOWN。
     */
    public synchronized Res ctrlEnter() {
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (route == Route.BT && viaSide() && side.mods()) {   // 自前の道で送った字の後ろに並ぶ
            if (!count(side.send("mod ctrl 1"))) return Res.DOWN;
            boolean ok = side.send("key enter");
            side.send("mod ctrl 0");
            return ok ? Res.OK : Res.DOWN;
        }
        if (route == Route.BT) {
            final int myGen = gen;
            runner.run(new Runnable() {
                public void run() {
                    synchronized (Out.this) {
                        awaitSend();
                        if (gen != myGen || editing || route != Route.BT) return;   // 道・並べ替えが変わった＝出さない
                        rep(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL | kmod(), Hid.ENTER));
                        repUp(Hid.KEYBOARD, Hid.keyboard(kmod(), 0));   // 段の Ctrl・Shift を押していればそれだけ残す
                    }
                }
            });
            return Res.OK;
        }
        if (!tcp(route).mods()) return Res.DOWN;
        boolean held = modDown[MOD_CTRL] && tcp(route).conn() == modConn[MOD_CTRL];
        if (!held && !line("mod ctrl 1")) return Res.DOWN;
        boolean ok = line("key enter");
        if (!held) line("mod ctrl 0");
        return ok ? Res.OK : Res.DOWN;
    }

    /**
     * 画面共有の「Ctrl」の列: Ctrl（shift なら Shift も）を押す→字を 1 つ→離す、を必ずそろえて 1 回（途中で画面を離れても PC に Ctrl が残らない＝
     * ここで押して離すまで済ませる）。段の Ctrl・Shift（ボタンの固定・1 回）は変えない。字は小文字・Enter は付けない。USB・Wi-Fi はサーバーの
     * 「mod」と「text」（修飾を押している間の英数はキーの番号で打つ）・Bluetooth はキーボードの報告。
     */
    public synchronized Res ctrlKey(char c, boolean shift) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        final int code = CtrlKeys.hid(c);
        if (code < 0) return Res.DOWN;
        final String word = Proto.text(String.valueOf(c));
        if (route == Route.BT && viaSide() && side.mods() && (!shift || side.shiftOk())) {   // 自前の道で送った字の後ろに並ぶ
            if (!count(side.send("mod ctrl 1"))) return Res.DOWN;
            if (shift) side.send("mod shift 1");
            boolean ok = side.send(word);
            if (shift) side.send("mod shift 0");
            side.send("mod ctrl 0");
            return ok ? Res.OK : Res.DOWN;
        }
        if (route == Route.BT) {
            final int myGen = gen;
            final int mod = Hid.MOD_CTRL | (shift ? Hid.MOD_SHIFT : 0);
            runner.run(new Runnable() {
                public void run() {
                    synchronized (Out.this) {
                        awaitSend();
                        if (gen != myGen || editing || route != Route.BT) return;   // 道・並べ替えが変わった＝出さない
                        rep(Hid.KEYBOARD, Hid.keyboard(mod, code));
                        repUp(Hid.KEYBOARD, Hid.keyboard(kmod(), 0));   // 段の Ctrl・Shift を押していればそれだけ残す
                    }
                }
            });
            return Res.OK;
        }
        Tcp t = tcp(route);
        if (!t.mods() || shift && !t.shiftOk()) return Res.DOWN;
        boolean ctrlHeld = modDown[MOD_CTRL] && t.conn() == modConn[MOD_CTRL];
        boolean shiftHeld = modDown[MOD_SHIFT] && t.conn() == modConn[MOD_SHIFT];
        if (shiftHeld && !shift) line("mod shift 0");   // ボタンで押したままの Shift は一度離す（Ctrl+Shift にしない）
        boolean ok = ctrlHeld || line("mod ctrl 1");
        if (ok) {
            if (shift && !shiftHeld) line("mod shift 1");
            ok = line(word);
            if (shift && !shiftHeld) line("mod shift 0");
            if (!ctrlHeld) line("mod ctrl 0");
        }
        if (shiftHeld && !shift) line("mod shift 1");
        return ok ? Res.OK : Res.DOWN;
    }

    /** 「Ctrl」の列の Shift が使えるか。 */
    public synchronized boolean canShift() {
        if (route == Route.BT) return true;
        Tcp t = route == null ? null : tcp(route);
        return t != null && t.shiftOk();
    }

    public synchronized Res text(String s) {
        return text(s, false);
    }

    /** 3本でなぞる鍵を今の道で出せるか（Bluetooth は HID の Win・USB・Wi-Fi はサーバーが caps gest を言った時だけ）。 */
    public synchronized boolean gestOk() {
        if (route == Route.BT) return true;
        Tcp t = route == null ? null : tcp(route);
        return t != null && t.gestOk();
    }

    /**
     * 3本でなぞる鍵（alttab・wintab・wind）。段の Ctrl・Shift は付けない（Ctrl＋Win＋D＝新しい仮想デスクトップにしない）＝
     * 押していれば一度離して打ち、押し直す。Bluetooth は HID のキーボードの報告で直に（自前の通り道のサーバーが古くても出せる）・
     * USB・Wi-Fi の Win の鍵は caps gest のサーバーだけ（古いサーバーは知らない鍵の名前で接続を切る）。alttab は 1.0 からある。
     */
    public synchronized Res gestKey(String name) {
        if (!"alttab".equals(name) && !"wintab".equals(name) && !"wind".equals(name)) return Res.DOWN;
        Res g = gateSend();
        if (g != Res.OK) return g;
        if (route == Route.BT) {
            int c = Hid.namedKey(name);
            if (c < 0) return Res.DOWN;
            rep(Hid.KEYBOARD, Hid.keyboard(c >> 8, c & 0xFF));   // 段の修飾は混ぜない
            repUp(Hid.KEYBOARD, Hid.keyboard(kmod(), 0));        // 離した後は段の修飾へ戻す
            return Res.OK;
        }
        if (!"alttab".equals(name) && !gestOk()) return Res.DOWN;
        boolean[] lift = liftMods(-1);
        boolean ok = line("key " + name);
        relandMods(lift);
        return ok ? Res.OK : Res.DOWN;
    }

    /** USB・Wi-Fi で今押している段の修飾（keep 以外）を一度離す（離した物の印を返す・後で relandMods）。 */
    private boolean[] liftMods(int keep) {
        boolean[] l = new boolean[2];
        Tcp t = route == null || route == Route.BT ? null : tcp(route);
        for (int k = 0; k < 2; k++) {
            if (k == keep || !modDown[k] || t == null || t.conn() != modConn[k]) continue;
            l[k] = line("mod " + MOD_NAME[k] + " 0");
        }
        return l;
    }

    private void relandMods(boolean[] l) {
        for (int k = 1; k >= 0; k--) if (l[k]) line("mod " + MOD_NAME[k] + " 1");
    }

    /** 今の道でつまむ＝Ctrl＋ホイールを送れるか（Bluetooth・caps mod のサーバー）。送れない道ではつまむを拡大にしない（スクロールのまま）。 */
    public synchronized boolean canCtrlWheel() {
        if (route == Route.BT) return true;
        Tcp t = route == null ? null : tcp(route);
        return t != null && t.mods();
    }

    /**
     * つまむ＝拡大・縮小（Ctrl＋ホイール n 段・+ で拡大）。段の Ctrl を押していなければ前後で押して離す（押していればそのまま）。
     * USB・Wi-Fi は「mod ctrl 1」「wheel n」「mod ctrl 0」（caps mod のサーバーだけ・古いサーバーは DOWN）・Bluetooth はキーボードの Ctrl とマウスのホイール。
     */
    public synchronized Res ctrlWheel(int n) {
        Res g = gateSend();
        if (g != Res.OK) return g;
        n = Math.max(-20, Math.min(20, n));
        if (n == 0) return Res.OK;
        if (route == Route.BT) {
            int now = kmod();
            flushAll();   // ためた動き・スクロールを先に（Ctrl を付けない）
            // 段の Shift は外して Ctrl だけ（Ctrl＋Shift＋ホイールにしない）
            if (now != Hid.MOD_CTRL && !rep(Hid.KEYBOARD, Hid.keyboard(Hid.MOD_CTRL, 0))) return Res.DOWN;
            for (byte[] r : Hid.wheels(buttons, n * bt.mult()[0])) rep(Hid.MOUSE, r);
            if (now != Hid.MOD_CTRL) repUp(Hid.KEYBOARD, Hid.keyboard(now, 0));
            return Res.OK;
        }
        Tcp t = route == null ? null : tcp(route);
        if (t == null || !t.mods()) return Res.DOWN;
        boolean[] lift = liftMods(MOD_CTRL);
        boolean held = modDown[MOD_CTRL] && t.conn() == modConn[MOD_CTRL];
        if (!held && !line("mod ctrl 1")) {
            relandMods(lift);
            return Res.DOWN;
        }
        boolean ok = line("wheel " + n);
        if (!held) line("mod ctrl 0");
        relandMods(lift);
        return ok ? Res.OK : Res.DOWN;
    }

    /**
     * 書くパネルの「送る」。数行の文を一度に入れるので、次の時は送らない（訳の Res を返す）:
     * Ctrl・Shift の段が入っている（全文が Ctrl＋字・改行が Ctrl＋Enter＝送信になる）＝MODS／
     * 改行を含み、改行を「送らない改行」で打てない道（Bluetooth のキーボード＝本物の Enter・caps に nl の無い古いサーバー）＝NO_NEWLINE。
     */
    public synchronized Res writeText(String s, boolean enter) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (modsOn()) return Res.MODS;
        if (s != null && s.indexOf('\n') >= 0) {
            boolean nl = route == Route.BT ? viaSide() && side.nlOk() : route != null && tcp(route) != null && tcp(route).nlOk();
            if (!nl) return Res.NO_NEWLINE;
        }
        return text(s, enter);
    }

    /** 文字（Bluetooth は ASCII だけ・1字ずつ押して離す・裏で順に）。enter＝打ち終わってから Enter（Bluetooth は同じ列の最後＝文字より先に出ない）。 */
    public synchronized Res text(String s, boolean enter) {
        Res g = gate();
        if (g != Res.OK) return g;
        if (route == Route.BT && viaSide()) {
            // 自前の道（サーバーが paste を言えば USB・Wi-Fi と同じく貼る＝PC の日本語入力で再変換されない）
            String cmd = usePaste && !modsOn() && side.paste() ? Proto.paste(s) : Proto.text(s);
            if (cmd == null) return Res.DOWN;
            boolean ok = count(side.send(cmd));
            if (ok && enter) side.send("key enter");
            return ok ? Res.OK : Res.DOWN;
        }
        if (route == Route.BT) {
            // Bluetooth は本物のキーボードと同じ＝ロック画面にも届く。文字の後に Enter を自動で付けると、
            // ロック中の PC でサインインの失敗を数えてしまう＝Bluetooth では付けない（Enter は明示のキーだけ）。
            final List<byte[]> reps = Hid.typing(s, keymap);
            if (reps == null) return Res.NOT_ASCII;
            if (imeOff && !modsOn()) {
                // PC の日本語入力が入っていると、英数のキーがローマ字として仮名に化ける。
                // 打つ前に IME オフのキー（HID の LANG2＝0x91・Windows の VK_IME_OFF＝Microsoft の日本語キーボードの資料）を1回押す。
                // 状態に関わらず「切」になる（切り替えではない）＝何度押しても同じ。報告の形は変えない（キーの番号は 0〜255 の中）。
                reps.add(0, Hid.keysUp());
                reps.add(0, Hid.keyboard(0, Hid.KEY_IME_OFF));
            }
            pressCtrl();   // Ctrl＋文字（Ctrl＋C 等）＝送る瞬間の Ctrl を typeOut で付ける（途中で切った時に残さない）
            final boolean once = onceDown();
            final int myGen = gen;
            runner.run(new Runnable() {
                public void run() {
                    typeOut(reps, myGen);
                    if (once) {
                        synchronized (Out.this) {
                            awaitSend();
                            if (gen == myGen) ctrlDone();   // 打ち終わってから離す（1回だけ）
                        }
                    }
                }
            });
            return Res.OK;
        }
        // 修飾を押していなければ、サーバーが言えば paste（PC のクリップボードに置いて Ctrl＋V）＝PC の日本語入力に化けない・
        // 改行で送信にならない。Ctrl・Shift の最中は今までどおり text（Ctrl＋C 等はキーで打つ）。
        // クリップボードを通すと画像の中身を壊す・遅いウィンドウで前の中身が貼られる・打った字が他のアプリに見える・
        // Ctrl＋V の効かない所で打てない＝⚙ で選んだ時だけ（既定は切＝1字ずつ Unicode）。
        String cmd = usePaste && !modsOn() && tcp(route).paste() ? Proto.paste(s) : Proto.text(s);
        if (cmd == null) return Res.DOWN;
        pressCtrl();
        boolean ok = line(cmd);
        if (ok && enter && !modsDown()) line("key enter");   // 命令の列で文字の後ろに並ぶ（Ctrl の時は付けない＝Ctrl＋Enter にしない）
        ctrlDone();
        return ok ? Res.OK : Res.DOWN;
    }

    private void typeOut(List<byte[]> reps, int myGen) {
        for (int i = 0; i < reps.size(); i++) {
            // BLE の列が長い間は待つ（錠の外で・10ms ごと・最長 2 秒・道や並べ替えが変われば止めて下で離す）＝長い文字で列が溢れて字が落ちない
            for (long w = 0; w < BACKLOG_WAIT_MS && gen == myGen && bt.backlog() > BACKLOG_MAX; w += BACKLOG_STEP_MS) {
                try {
                    Thread.sleep(BACKLOG_STEP_MS);
                } catch (InterruptedException e) {
                    synchronized (this) {
                        awaitSend();
                        repUp(Hid.KEYBOARD, Hid.keysUp());
                        modDown[0] = modDown[1] = false;
                    }
                    return;
                }
            }
            synchronized (this) {
                awaitSend();   // 確かめる前に待つ＝確かめてから送るまでに割り込まれない
                if (gen != myGen || editing || route != Route.BT) {   // 道が変わった・並べ替えに入った＝止めて離す
                    if (i % 2 == 1) repUp(Hid.KEYBOARD, Hid.keysUp());
                    if (i % 2 == 1) modDown[0] = modDown[1] = false;   // keysUp で Ctrl も離れた
                    return;
                }
                byte[] r = reps.get(i).clone();
                r[0] |= (byte) kmod();   // 今 Ctrl を押していれば付ける（切った後は付けない＝押したまま残さない）
                if (i % 2 == 1) repUp(Hid.KEYBOARD, r);
                else rep(Hid.KEYBOARD, r);
            }
            long p = pace;
            if (p > 0) {
                try {
                    Thread.sleep(p);
                } catch (InterruptedException e) {
                    synchronized (this) {
                        awaitSend();
                        repUp(Hid.KEYBOARD, Hid.keysUp());
                        modDown[0] = modDown[1] = false;
                    }
                    return;
                }
            }
        }
    }

    /** 全部離す（今の道で）。並べ替えの間も、入る時に呼ぶ（editing を立てる前）。 */
    public synchronized void releaseAll() {
        awaitSend();
        Route r = route;
        holding = false;
        gen++;   // 送りかけの文字も止める（画面を離れた後に打ち続けない）
        dropPending();   // ためた動きは出さない（離した後に動かない）
        dropTouch();     // 指の印も下ろす（空の報告を止める）
        dropCtrl();      // Ctrl も切に（下の keysUp・release で離れる）
        if (editing || r == null) {
            buttons = 0;
            return;
        }
        if (r == Route.BT) {
            buttons = 0;
            bt.drop();   // 列に残った押す・動きを先に捨てる（離した後に押されない）
            repUp(Hid.MOUSE, Hid.mouse(0, 0, 0, 0));
            repUp(Hid.KEYBOARD, Hid.keysUp());
            if (ptp != null && ptp.active()) {   // 1.7: パネルの指もその場で全部離す（道が変わる前に Windows へ Tip 0 を届ける）
                ptp.clear();
                byte[] f = ptp.frame(clock.now());
                if (f != null && ptpActive()) repUp(Ptp.ID_INPUT, f);
            }
        } else {
            line("release");
            if (ptp != null && ptp.active()) {
                ptp.clear();
                ptp.frame(clock.now());
            }
        }
    }

    /** 1秒ごとくらいに呼ぶ: Bluetooth の押したままの時間切れ。離したら true（listener へも）。 */
    public boolean tick() {
        Listener l;
        synchronized (this) {
            if (route == Route.BT) awaitSend();   // USB・Wi-Fi の時は待たない
            int up = bt.up() ? 1 : 0;   // 切れて戻った（PC の HID の層が押したままを離したかは Windows 頼み＝送り直す・報告 2 通）
            if (up == 1 && btSeen != 1) {
                btUpAt = clock.now();
                if (btSeen == 0) btBack = true;   // 一度つながってから切れて戻った時だけ（起動の後の初めのつながりは離し直さない＝先に押した Ctrl を消さない）
            }
            if (up == 1 || btSeen == 1) btSeen = up;   // まだ一度もつながっていない間（-1）は切れを数えない
            if (btBack && route == Route.BT && !editing) {
                btBack = false;
                dirty = true;
            }
            if (route == Route.BT && !editing && bt.releaseLost()) dirty = true;   // BLE が離す報告を捨てた＝離し直す
            if (dirty && route == Route.BT && !editing) {   // 離しそこねた物を、通るまで送り直す
                boolean m = resend(Hid.MOUSE, Hid.mouse(buttons, 0, 0, 0)), k = resend(Hid.KEYBOARD, Hid.keysUp());
                if (k) dropCtrl();   // keysUp で Ctrl も離れる
                if (m && k) dirty = false;
            } else if (route != Route.BT) {
                dirty = false;   // 道が変わった＝Bluetooth は切れて PC が離す
            }
            if (route != Route.BT || buttons == 0 || clock.now() - lastMove <= HOLD_MS) return false;
            buttons = 0;
            holding = false;
            repUp(Hid.MOUSE, Hid.mouse(0, 0, 0, 0));
            l = listener;
        }
        if (l != null) l.released();
        return true;
    }

    /** USB・Wi-Fi のサーバーが時間切れで離した（Link の released）。 */
    public void tcpReleased() {
        holding = false;
        synchronized (this) {
            dropCtrl();   // サーバーが時間切れで離した＝Ctrl も離れている
        }
    }

    /** 今の道が切れた（PC は切断で全部離している）: 押したまま中を下ろす＝切り替えを止めたままにしない。送りかけの文字も止める。 */
    public synchronized void lost() {
        dropPending();
        dropTouch();
        dropPtp();
        dropCtrl();   // 切れた＝PC は Ctrl も離している
        if (holding || buttons != 0) {
            holding = false;
            buttons = 0;
            gen++;
        }
    }
}
