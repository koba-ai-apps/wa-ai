import io.github.kobaaiapps.waai.core.ConvSay;
import io.github.kobaaiapps.waai.core.Front;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.StatusLine;

import java.nio.charset.StandardCharsets;
import java.util.Base64;

/**
 * 起動の最初の画面の決め（Front.first）・画面を映すかの決め（Front.wantView）・
 * 下のバーの使用量をどの AI のにするか（StatusLine.usageService・usageBar）の試験（javac と java だけ）。
 * チャットが土台（Front.first・settle・chatHome）・画面と担当の開け閉めの伝え直し（ConvSay.resync・開き直し等の順の組み合わせ＝seq）。
 * つないでいる途中の打ち切り（Front.gaveUp・settle の GIVEUP）・前回が Bluetooth（Front.first の lastBt）・担当につながった時点で Bluetooth（settle の btSure）。
 */
public class FrontTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    /** 3 つの群（Claude・Codex・Gemini）の「usage2」行。"-" は記録なし。 */
    static Model.Usage usage2(String c, String x, String g) {
        return Model.usage("usage2 " + c + " " + x + " " + g);
    }

    static String grp(String label, int pct) {
        return "1765400000000:p:" + b64(label) + "," + pct + ",-";
    }

    static String show(StatusLine.Bar b) {
        StringBuilder s = new StringBuilder(b.name).append('|');
        for (StatusLine.Part p : b.parts) s.append(p.name).append(' ').append(p.pct).append(';');
        return s + (b.dash ? "|—" : "");
    }

    public static void main(String[] a) {
        first();
        firstGuards();
        view();
        service();
        bar();
        cycle();
        convSay();
        seq();
        System.out.println("FrontTest ok（" + n + "）");
    }

    static void first() {
        // 起動の最初の描きからチャット（サーバーにつながるのを待たない）
        eq(Front.Pick.CHAT, Front.first(true, true, false, false), "起動した最初はつながる前でもチャット");
        eq(Front.Pick.PAD, Front.first(false, true, false, false), "回して作り直した・共有から来た＝最初の画面を決め直さない");
        eq(Front.Pick.PAD, Front.first(true, false, false, false), "⚙「会話の板」が切＝今まで通りトラックパッド");
        eq(Front.Pick.PAD, Front.first(true, true, true, false), "閲覧のみの間は起動の最初にチャットを開かない");
        // 前回の道が Bluetooth（チャットを出せない道）＝毎回 15 秒「チャット画面を開けません」を見せずトラックパッドから
        eq(Front.Pick.PAD, Front.first(true, true, false, true), "前回が Bluetooth＝トラックパッドから始める");
        eq(true, Front.isBtLetter("B"), "前回の道の覚え B＝Bluetooth");
        eq(false, Front.isBtLetter("W"), "前回が Wi-Fi・Tailscale＝チャットから");
        eq(false, Front.isBtLetter("U"), "前回が USB＝チャットから");
        eq(false, Front.isBtLetter(""), "覚えが無い（初めて）＝チャットから");
        // 前回の道の覚え方（B は BT だけが 10 秒以上続き網の道が上がらなかった時だけ・U・W は直ちに）
        Front.RouteMemo m = new Front.RouteMemo();
        eq(null, m.step(0, null, false), "道が上がっていない＝覚えない");
        eq("W", m.step(1000, "W", true), "Wi-Fi・Tailscale が上がった＝直ちに覚える");
        eq("U", m.step(2000, "U", true), "USB が上がった＝直ちに覚える");
        eq(null, m.step(3000, "B", false), "BT だけが上がった瞬間は覚えない");
        eq(null, m.step(3000 + Front.RouteMemo.BT_HOLD_MS - 1, "B", false), "BT だけが 10 秒に満たない＝覚えない（BT のマウス操作を少し使っただけ）");
        eq("B", m.step(3000 + Front.RouteMemo.BT_HOLD_MS, "B", false), "BT だけが 10 秒続いた＝B を覚える");
        eq("B", m.step(60000, "B", false), "続く間は B のまま");
        eq("W", m.step(61000, "W", true), "網の道が上がれば直ちに上書き（次の起動はチャットから）");
        Front.RouteMemo m2 = new Front.RouteMemo();
        eq(null, m2.step(0, "B", false), "BT が上がった");
        eq(null, m2.step(5000, "B", true), "BT のまま網の道（Tailscale 等）も上がった＝BT だけではない（道は BT でも覚えない）");
        eq(null, m2.step(20000, "B", true), "網の道が上がっている間は 10 秒たっても B を覚えない");
        eq(null, m2.step(21000, "B", false), "網の道が落ちた＝BT だけの数えは最初から");
        eq("B", m2.step(21000 + Front.RouteMemo.BT_HOLD_MS, "B", false), "そこから 10 秒続けば覚える");
        Front.RouteMemo m3 = new Front.RouteMemo();
        eq(null, m3.step(0, "B", false), "BT が上がった");
        eq(null, m3.step(8000, null, false), "10 秒の前に道が切れた＝数えは捨てる");
        eq(null, m3.step(9000, "B", false), "また上がった＝数え直し");
        eq(null, m3.step(9000 + Front.RouteMemo.BT_HOLD_MS - 1, "B", false), "切れる前からの 10 秒を足さない");
        // チャットを出した後、サーバーの様子が分かった時の続き
        eq(Front.Pick.CHAT, Front.settle(true, false, false, false, 0), "受け口が会話を出せる＝今の openConv の決め（一覧か前の会話）");
        eq(Front.Pick.WAIT, Front.settle(false, true, false, false, 0), "まだつないでいる＝「接続中…」で待つ");
        eq(Front.Pick.WAIT, Front.settle(false, true, false, false, Front.PENDING_MAX_MS - 1), "つないでいる間は 60 秒まではトラックパッドへ戻さず待つ（チャットが土台）");
        eq(Front.Pick.WAIT, Front.settle(false, false, false, false, Front.WAIT_MS - 1), "出せない道（Bluetooth 等）でも起動直後は待つ（すぐ Wi-Fi へ替わる事がある）");
        eq(Front.Pick.PAD, Front.settle(false, false, false, false, Front.WAIT_MS), "出せない道のまま待ちが過ぎた＝トラックパッドを土台に");
        eq(Front.Pick.KEEP, Front.settle(true, false, false, true, 0), "待つ間に触った＝勝手に替えない");
        eq(Front.Pick.KEEP, Front.settle(false, false, false, true, Front.WAIT_MS), "触った後は出せなくてもトラックパッドへ替えない");
        // つないでいる途中の長期化（道が決まらない・接続が上がらない・caps が来ない）＝永遠に「接続中…」のままにしない
        eq(Front.Pick.GIVEUP, Front.settle(false, true, false, false, Front.PENDING_MAX_MS), "60 秒つながらない＝「PC に接続できません」（トラックパッドへは勝手に落とさない）");
        eq(Front.Pick.GIVEUP, Front.settle(false, true, false, false, Front.PENDING_MAX_MS * 10), "それ以後も同じ（つながれば CHAT へ進める）");
        eq(Front.Pick.CHAT, Front.settle(true, true, false, false, Front.PENDING_MAX_MS * 10), "長く待った後でもつながれば CHAT");
        eq(Front.Pick.KEEP, Front.settle(false, true, false, true, Front.PENDING_MAX_MS * 10), "長く待っても触った後は替えない");
        eq(false, Front.gaveUp(true, Front.PENDING_MAX_MS - 1), "途中が 60 秒未満＝まだ「接続中…」");
        eq(true, Front.gaveUp(true, Front.PENDING_MAX_MS), "途中が 60 秒＝「PC に接続できません」");
        eq(false, Front.gaveUp(false, Front.PENDING_MAX_MS * 10), "途中でなければ（出せない道・つながった）打ち切りは出さない");
        // 担当につながった時点で道が Bluetooth と決まっている＝15 秒を待たずトラックパッドへ
        eq(Front.Pick.PAD, Front.settle(false, false, true, false, 0), "つながった時点で道が Bluetooth＝待たずにトラックパッド");
        eq(Front.Pick.CHAT, Front.settle(true, false, true, false, 0), "受け口が会話を出せるなら Bluetooth の印より優先（チャット）");
        eq(Front.Pick.KEEP, Front.settle(false, false, true, true, 0), "触った後は Bluetooth でも替えない");
    }

    static void firstGuards() {
        // チャットが土台か（閉じる・戻るでチャットへ戻る）
        eq(true, Front.chatHome(true, false, true, false), "会話の板が入・出せる＝チャットが土台");
        eq(true, Front.chatHome(true, false, false, true), "つないでいる間もチャットが土台（「つないでいます…」）");
        eq(false, Front.chatHome(true, false, false, false), "出せない道（Bluetooth・古い受け口）＝トラックパッドが土台");
        eq(false, Front.chatHome(false, false, true, false), "⚙「会話の板」が切＝トラックパッドが土台");
        eq(false, Front.chatHome(true, true, true, false), "閲覧のみ＝トラックパッドが土台");
        // 保存の値と今映すかを分ける
        eq(false, Front.screenOn(-1, true), "起動の最初・チャットを開いた間は、保存が入でも今は映さない");
        eq(true, Front.screenOn(1, false), "「PC の画面」を押した＝保存が切でも映す");
        eq(true, Front.screenOn(0, true), "押していなければ保存の値に従う（入）");
        eq(false, Front.screenOn(0, false), "押していなければ保存の値に従う（切）");
    }

    static void convSay() {
        // 言った覚えは道と接続の番ごと
        eq(false, ConvSay.needs(1, 5, 1, 5, true, true, false), "同じ道・同じ接続で言い終えている＝言わない");
        eq(true, ConvSay.needs(1, 6, 1, 5, true, true, false), "同じ道でも接続の番が替わった（Wi-Fi が Tailscale で張り直した）＝言い直す");
        eq(true, ConvSay.needs(0, 5, 1, 5, true, true, false), "別の道（USB）で言った物を今の道（Wi-Fi）の分と数えない");
        eq(true, ConvSay.needs(1, 5, -1, -1, false, true, false), "まだ言っていない");
        eq(true, ConvSay.needs(1, 5, 1, 5, false, true, false), "閉じた形で言った＝開いたら言い直す");
        eq(true, ConvSay.needs(1, 5, 1, 5, true, true, true), "見る会話を選び直した");
        // 送った後に接続が替わっていれば言ったと数えない
        eq(true, ConvSay.sameConn(1, 5, 1, 5, true), "同じ接続のまま");
        eq(false, ConvSay.sameConn(1, 5, 1, 6, true), "言っている間に接続の番が替わった");
        eq(false, ConvSay.sameConn(1, 5, 0, 5, true), "言っている間に道が替わった");
        eq(false, ConvSay.sameConn(1, 5, 1, 5, false), "言った後に切れた");
        eq(false, ConvSay.sameConn(1, 5, -2, 5, true), "別の道の係に替わった");
        // 言えなかった後は、見回りごとに送り直さない
        eq(true, ConvSay.gapOk(1000, 0), "言えなかった事が無ければ言える");
        eq(false, ConvSay.gapOk(1000 + ConvSay.FAIL_GAP_MS - 1, 1000), "言えなかった直後は待つ");
        eq(true, ConvSay.gapOk(1000 + ConvSay.FAIL_GAP_MS, 1000), "間があいたら言い直す");
        eq(true, ConvSay.FAIL_GAP_MS > 250, "見回り（0.25 秒）より長い");
        // 一覧が来ない時の頼み直し
        eq(false, ConvSay.retryDue(1000, 0, 0, 0, false, false), "まだ言っていない");
        eq(false, ConvSay.retryDue(3000, 1, 0, 0, false, false), "言ってから 4 秒たっていない");
        eq(true, ConvSay.retryDue(4001, 1, 0, 0, false, false), "一覧が 4 秒来ない＝今の接続で頼み直す");
        eq(false, ConvSay.retryDue(6000, 1, 5000, 1, false, false), "前に頼み直してから 4 秒たっていない");
        eq(true, ConvSay.retryDue(9500, 1, 5000, 1, false, false), "2 回目");
        eq(false, ConvSay.retryDue(20000, 1, 16000, 3, false, false), "3 回の後は 15 秒ごと（まだ 4 秒）");
        eq(true, ConvSay.retryDue(31001, 1, 16000, 3, false, false), "一覧がまったく来なければ 15 秒ごとに続ける");
        eq(false, ConvSay.retryDue(31001, 1, 16000, 3, true, true), "一覧が来た後は回数で止める（読めない行で回り続けない）");
        eq(true, ConvSay.retryDue(9000, 1, 0, 0, true, true), "一覧は来たが見ている会話の始めが来ない＝最初の数回は頼み直す");
        eq(false, ConvSay.retryDue(9000, 1, 0, 0, true, false), "一覧も流れの始めも来ている");
    }

    /**
     * 画面と担当の開け閉めのずれ。
     * 画面（パネルを出しているか）と担当（RemoteService の convOpen・言った道と接続）とサーバー（接続ごとに最後に受けた sessions）をまねて、
     * 開き直し・裏から戻る・つなぎ直し・道の替わり・主と監視の入れ替え・トラックパッドとの行き来の全部の順で、
     * 最後に「今の接続へ届いた sessions」が画面のパネルと合う（パネルが出ていれば on）ことを確かめる。担当の決めは convStep と同じ ConvSay.needs、
     * 画面の伝え直しは syncConvOpen と同じ ConvSay.resync。
     */
    static final class Sim {
        final boolean resync;   // false＝古い版（画面から伝え直さない）
        final boolean keepSvc;  // 裏へ回っても担当が残る（⚙ の Bluetooth が入）
        boolean shown = true;   // 画面にパネルが出ている（起動の最初からチャット）
        boolean svcAlive = true, bound = true, up = true;
        boolean open = true;    // 担当の convOpen
        int which = 1, conn = 1, from = -1, saidConn = -1;
        boolean said;
        final java.util.Map<Integer, Boolean> server = new java.util.HashMap<>();   // 接続の番 → 最後に受けた sessions（on＝true）

        Sim(boolean resync, boolean keepSvc) {
            this.resync = resync;
            this.keepSvc = keepSvc;
            step();
        }

        /** 担当の見回り（convStep の言う・言わないの決めだけ）。 */
        void step() {
            if (!svcAlive || !up) return;
            if (!ConvSay.needs(which, conn, from, saidConn, said, open, false)) return;
            server.put(conn, open);
            from = which;
            saidConn = conn;
            said = open;
        }

        void ui() {   // 画面が前に出た・担当につながった・毎秒（syncConvOpen）
            if (!resync || !bound) return;
            int d = ConvSay.resync(shown, false, open);
            if (d != 0) open = d > 0;
            step();
        }

        void ev(char e) {
            switch (e) {
                case 'L':   // 画面を離れる（ホーム・別のアプリ）＝担当から外れ、監視（notify）が張る・主の接続は止まる
                    bound = false;
                    up = false;
                    if (!keepSvc) svcAlive = false;
                    break;
                case 'S':   // 戻る: 担当が起きて（止まっていれば新しく作られ＝開いていない）主の接続が張られる（画面がつながるより先のことがある）
                    if (!svcAlive) {
                        svcAlive = true;
                        open = false;
                        from = saidConn = -1;
                        said = false;
                    }
                    up = true;
                    conn++;
                    step();
                    break;
                case 'B':   // 画面が担当につながった（onServiceConnected）・前に出た（onResume）
                    if (!svcAlive) ev('S');   // 結ぶと担当が起きる（BIND_AUTO_CREATE）
                    bound = true;
                    if (open && !shown) shown = true;   // 回して作り直した時の今までの戻し（担当が開いていればパネルを出す）
                    ui();
                    break;
                case 'C':   // つなぎ直し（Wi-Fi が Tailscale で張り直した・主と監視の入れ替えの後）
                    if (!svcAlive) break;
                    up = true;
                    conn++;
                    step();
                    break;
                case 'W':   // 道が替わった（Wi-Fi ⇄ USB）
                    if (!svcAlive) break;
                    which = 1 - which;
                    conn++;
                    step();
                    break;
                case 'X':   // 接続が切れた（まだ張り直していない）
                    up = false;
                    break;
                case 'P':   // 「⋯」の「トラックパッド」＝パネルをしまう（closeConv）
                    if (!bound || !shown) break;
                    shown = false;
                    open = false;
                    step();
                    break;
                case 'H':   // 閉じる・戻る＝土台のチャットへ（openChatHome）
                    if (!bound || shown) break;
                    shown = true;
                    open = true;
                    step();
                    break;
                case 'T':   // 毎秒の見回り
                    ui();
                    break;
            }
        }

        /** 落ち着いた後（画面が前・担当につながっている・接続が上がっている）。 */
        boolean settled() {
            if (!svcAlive || !up) ev('S');
            if (!bound) ev('B');
            ev('T');
            Boolean got = server.get(conn);
            return got != null && got == shown;
        }
    }

    static void seq() {
        char[] evs = {'L', 'S', 'B', 'C', 'W', 'X', 'P', 'H', 'T'};
        int total = 0, oldBad = 0;
        String oldExample = null;
        for (int len = 1; len <= 6; len++) {
            int[] idx = new int[len];
            while (true) {
                StringBuilder s = new StringBuilder();
                for (int i : idx) s.append(evs[i]);
                for (boolean keep : new boolean[]{false, true}) {
                    Sim m = new Sim(true, keep);
                    for (char c : s.toString().toCharArray()) m.ev(c);
                    if (!m.settled()) throw new AssertionError("開け閉めのずれ: " + s + (keep ? "（係が残る）" : "") + " 板 " + m.shown + "・受け口 " + m.server.get(m.conn));
                    total++;
                    Sim old = new Sim(false, keep);
                    for (char c : s.toString().toCharArray()) old.ev(c);
                    if (!old.settled()) {
                        oldBad++;
                        if (oldExample == null) oldExample = s.toString();
                    }
                }
                int k = len - 1;
                while (k >= 0 && ++idx[k] == evs.length) idx[k--] = 0;
                if (k < 0) break;
            }
        }
        n++;
        // まねが実機の不具合を写せている（伝え直さない以前の版では、離れて戻るとパネルが出たままサーバーは off のまま）
        eq(true, oldBad > 0, "伝え直さない作りでは崩れる順がある（例 " + oldExample + "）");
        Sim bug = new Sim(false, false);
        for (char c : "LSB".toCharArray()) bug.ev(c);
        eq(false, bug.settled(), "1.89.0: 板を出したまま離れて戻る＝受け口は sessions off のまま（実機 12/12 の記録と同じ）");
        Sim fix = new Sim(true, false);
        for (char c : "LSB".toCharArray()) fix.ev(c);
        eq(true, fix.settled(), "1.89.1: 戻った画面が係へ「開いている」を伝え直す＝今の接続へ sessions on");
        eq(Boolean.TRUE, fix.server.get(fix.conn), "最後に今の接続へ届いたのは sessions on");
        System.out.println("  開け閉めの順の組み合わせ " + total + " 通り（伝え直さない作りで崩れる順 " + oldBad + "）");
        // resync の決め
        eq(1, ConvSay.resync(true, false, false), "板が出ている・係は閉じている＝開いていると伝える");
        eq(0, ConvSay.resync(true, false, true), "合っている");
        eq(-1, ConvSay.resync(false, false, true), "板が無い・係は開いている＝閉じていると伝える");
        eq(0, ConvSay.resync(true, true, false), "しまう途中（もう閉じたと伝えてある）＝開き直さない");
        eq(-1, ConvSay.resync(true, true, true), "しまう途中なのに係が開いている＝閉じていると伝える");
    }

    static void view() {
        eq(true, Front.wantView(true, false), "映す入・チャットが出ていない＝映す");
        eq(false, Front.wantView(true, true), "チャットが出ている間は映さない（view を言わない）");
        eq(false, Front.wantView(false, false), "映す入でなければ映さない");
        eq(false, Front.wantView(false, true), "どちらも違えば映さない");
        eq(true, Front.audioAllowed(false), "チャットが出ていなければ音は今まで通り");
        eq(false, Front.audioAllowed(true), "チャットが出ている間は音も止める");
    }

    static void service() {
        eq(0, StatusLine.usageService(true, null, false, null), "一覧は Claude（今まで通り）");
        eq(0, StatusLine.usageService(true, "xcli", true, "codex"), "一覧では会話の係は見ない");
        eq(0, StatusLine.usageService(false, null, true, "claude"), "Claude の会話");
        eq(0, StatusLine.usageService(false, null, true, null), "係の無い古い会話は Claude");
        eq(1, StatusLine.usageService(false, null, true, "codex"), "Codex の会話");
        eq(2, StatusLine.usageService(false, null, true, "gemini"), "Antigravity の会話（gemini）");
        eq(2, StatusLine.usageService(false, null, true, "antigravity"), "Antigravity の会話（antigravity）");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, true, "local"), "ローカルの会話は出さない");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, false, null), "会話がまだ見つからない間は Claude にしない");
        eq(1, StatusLine.usageService(false, "xcli", false, null), "新しい会話の画面＝選んだ AI（Codex）");
        eq(2, StatusLine.usageService(false, "gcli", false, null), "新しい会話の画面＝Antigravity");
        eq(0, StatusLine.usageService(false, "ccli", false, "codex"), "新しい会話の画面は前の会話の係を見ない");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, "local", false, null), "新しい会話（ローカル）は出さない");
        eq(2, StatusLine.serviceOf("antigravity"), "serviceOf も antigravity は 2");
    }

    static void bar() {
        Model.Usage all = usage2(grp("5-hour limit", 42), grp("Codex・5時間", 12), grp("Gemini 5時間", 14));
        eq("Claude|5時間 42%;", show(StatusLine.usageBar(true, null, false, null, true, all)), "一覧は Claude の群");
        eq("Claude|5時間 42%;", show(StatusLine.usageBar(false, null, true, "claude", true, all)), "Claude の会話は Claude の群");
        eq("Codex|5時間 12%;", show(StatusLine.usageBar(false, null, true, "codex", true, all)), "Codex の会話は Codex の群");
        eq("Gemini|5時間 14%;", show(StatusLine.usageBar(false, null, true, "gemini", true, all)), "Antigravity の会話は Gemini の群");
        eq("Codex|5時間 12%;", show(StatusLine.usageBar(false, "xcli", false, null, true, all)), "新しい Codex の会話の画面");
        // その AI の使用量が来ていない時は別の AI の数を出さない
        Model.Usage onlyClaude = usage2(grp("5-hour limit", 42), "-", "-");
        eq("Codex||—", show(StatusLine.usageBar(false, null, true, "codex", true, onlyClaude)), "Codex の群が無い＝「Codex —」（Claude の 42% を出さない）");
        eq("Gemini||—", show(StatusLine.usageBar(false, null, true, "gemini", true, onlyClaude)), "Gemini の群が無い＝「Gemini —」");
        eq("Claude|5時間 42%;", show(StatusLine.usageBar(false, null, true, "claude", true, onlyClaude)), "Claude の群はそのまま");
        eq("Codex||—", show(StatusLine.usageBar(false, null, true, "codex", true, null)), "まだ何も来ていない＝「Codex —」");
        eq("Codex||—", show(StatusLine.usageBar(false, null, true, "codex", false, all)), "受け口が使用量を言えない＝「Codex —」");
        // 旧いサーバー（枠の並びを名前で振り分け）でも別の AI の数は混ざらない
        Model.Usage legacy = Model.usage("usage 1765400000000 p " + b64("5-hour limit") + ",42,-");
        eq("Codex||—", show(StatusLine.usageBar(false, null, true, "codex", true, legacy)), "旧い受け口: Codex の枠が無ければ —");
        // 一覧は今まで通り（来ていなければ何も出さない＝「—」にしない）
        eq("Claude|", show(StatusLine.usageBar(true, null, false, null, true, null)), "一覧で来ていなければ何も出さない");
        // 出さない担当
        StatusLine.Bar none = StatusLine.usageBar(false, null, true, "local", true, all);
        eq(StatusLine.NO_SERVICE, none.service, "ローカルは係なし");
        eq(true, none.parts.isEmpty() && !none.dash && none.name.isEmpty(), "ローカルは何も出さない（「—」も出さない）");
    }

    /** 一覧の間は使用量の来ている AI を順番に（5 秒ごと・タップでも次へ・来ていない AI は飛ばす）。 */
    static void cycle() {
        Model.Usage all = usage2(grp("5-hour limit", 42), grp("Codex・5時間", 12), grp("Gemini 5時間", 14));
        Model.Usage noCodex = usage2(grp("5-hour limit", 42), "-", grp("Gemini 5時間", 14));
        Model.Usage onlyCodex = usage2("-", grp("Codex・5時間", 12), "-");
        eq(java.util.Arrays.asList(0, 1, 2), StatusLine.usageServices(true, all), "3 つとも来ている");
        eq(java.util.Arrays.asList(0, 2), StatusLine.usageServices(true, noCodex), "来ていない Codex は飛ばす");
        eq(java.util.Arrays.asList(1), StatusLine.usageServices(true, onlyCodex), "Codex だけ");
        eq(true, StatusLine.usageServices(false, all).isEmpty(), "受け口が使用量を言えない＝無し");
        eq(true, StatusLine.usageServices(true, null).isEmpty(), "まだ何も来ていない＝無し");
        eq(2, StatusLine.nextService(java.util.Arrays.asList(0, 2), 0), "Claude の次は（Codex を飛ばして）Gemini");
        eq(0, StatusLine.nextService(java.util.Arrays.asList(0, 2), 2), "最後の次は最初");
        eq(2, StatusLine.nextService(java.util.Arrays.asList(0, 2), 1), "今の AI が並びに無い＝その後の最初");
        eq(0, StatusLine.nextService(java.util.Arrays.asList(0, 2), StatusLine.NO_SERVICE), "初めは最初（Claude）");
        eq(StatusLine.NO_SERVICE, StatusLine.nextService(new java.util.ArrayList<Integer>(), 0), "来ている AI が無い");

        StatusLine.Cycle c = new StatusLine.Cycle();
        java.util.List<Integer> av = StatusLine.usageServices(true, all);
        eq(0, c.pick(av, 1000), "初めは Claude");
        eq(0, c.pick(av, 1000 + StatusLine.CYCLE_MS - 1), "5 秒たつまでは替えない");
        eq(1, c.pick(av, 1000 + StatusLine.CYCLE_MS), "5 秒で Codex");
        eq(2, c.pick(av, 1000 + 2 * StatusLine.CYCLE_MS), "次の 5 秒で Gemini");
        eq(0, c.pick(av, 1000 + 3 * StatusLine.CYCLE_MS), "一回りして Claude");
        eq(1, c.tap(av, 1000 + 3 * StatusLine.CYCLE_MS + 100), "タップですぐ次（Codex）");
        eq(1, c.pick(av, 1000 + 4 * StatusLine.CYCLE_MS), "タップから 5 秒たつまでは替えない");
        eq(2, c.pick(av, 1000 + 4 * StatusLine.CYCLE_MS + 100), "タップから 5 秒で次");
        long t = 1000 + 4 * StatusLine.CYCLE_MS + 200;
        eq(2, c.pick(StatusLine.usageServices(true, noCodex), t), "Codex が来なくなっても、出している Gemini は時間まで続ける");
        eq(1, c.pick(StatusLine.usageServices(true, onlyCodex), t + 100), "出している AI が来なくなった＝待たずに来ている AI へ");
        eq(StatusLine.NO_SERVICE, c.pick(new java.util.ArrayList<Integer>(), t + 200), "どれも来ていない＝出さない");
        eq(0, c.pick(av, t + 300), "また来たら最初（Claude）から");
        // 一覧のバー（「—」は出さない）
        eq("Codex|5時間 12%;", show(StatusLine.listBar(1, true, all)), "一覧で Codex の番");
        eq("Gemini|5時間 14%;", show(StatusLine.listBar(2, true, all)), "一覧で Gemini の番");
        eq("|", show(StatusLine.listBar(StatusLine.NO_SERVICE, true, all)), "番が無い＝何も出さない");
        eq("Claude|", show(StatusLine.listBar(0, false, all)), "受け口が使用量を言えない＝何も出さない（「—」にしない）");
    }
}
