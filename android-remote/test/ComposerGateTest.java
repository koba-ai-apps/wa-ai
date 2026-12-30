import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.CliKeep;
import io.github.kobaaiapps.waai.core.ComposerGate;
import io.github.kobaaiapps.waai.core.Conv;

/**
 * 会話の入力欄を出すか・打てるか・送れない訳（core/ComposerGate）と、
 * 許可・質問のフックの問いの間のカード（印 a＋l＋o・Conv.markCliSay の hookAsk）の試験（javac と java だけ）。
 * 決まり: 会話を開いている間は欄を隠さない・送れる会話に「閲覧のみ」を出さない・送れない時は欄と訳を 1 行。
 */
public class ComposerGateTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static final String L = lid(1);

    /** 一覧（L だけ・印 marks・担当 src）。say＝clisay のサーバー（Link と同じに markCliSay を通す）。 */
    static List<Conv.Item> list(String marks, String src, boolean say) {
        List<Conv.Item> l = Conv.sessions("sessions " + L + "," + b64("AI連携ソフトの解析と計画＠自") + ",1000," + marks + ",-," + src);
        if (l == null) throw new AssertionError("一覧が読めない: " + marks);
        return say ? Conv.markCliSay(l) : l;
    }

    /** 会話を開いている（パネルが見えている・一覧でない・新しい会話でない）時の決め。 */
    static ComposerGate.Gate open(boolean sayOk, boolean convOk, boolean cliSayOk, Conv.Item it) {
        return ComposerGate.decide(true, false, false, L, sayOk, convOk, cliSayOk, it);
    }

    public static void main(String[] a) {
        pages();
        cliBusy();
        hookAsk();
        reconnect();
        readOnly();
        never();
        texts();
        sendWhy();
        System.out.println("ComposerGateTest ok（" + n + "）");
    }

    /** 隠すのはパネルを出していない時と一覧の間だけ。新しい会話の形はいつも送れる形。 */
    static void pages() {
        Conv.Item it = list("rob", "claude", true).get(0);
        ok(!ComposerGate.decide(false, false, false, L, true, true, true, it).shown, "板が見えていなければ隠す");
        ok(!ComposerGate.decide(true, false, true, L, true, true, true, it).shown, "一覧の間は隠す（どの会話へ打つか決まっていない）");
        ok(!ComposerGate.decide(true, false, false, null, true, true, true, null).shown, "見たい会話が無ければ隠す");
        ComposerGate.Gate g = ComposerGate.decide(true, true, true, null, false, false, false, null);
        ok(g.shown && g.open && g.editable && g.reason == null, "新しい会話の形は送れる形（一覧の印・つながりに依らない）");
        g = open(true, true, true, null);
        ok(g.shown && g.open && g.reason == null, "一覧がまだ来ていない（札が無い）間も欄は出す（送れるかは Conv.canSend）");
    }

    /** 考え中（busy）の CLI の会話: 印 b の有無と、作業中の送信（canSendBusy・cliq）。 */
    static void cliBusy() {
        Conv.Board bd = new Conv.Board();
        bd.watch(L);
        bd.start(L, 3);
        bd.state(3, "busy");
        Conv.Item b = list("rob", "claude", true).get(0);
        ComposerGate.Gate g = open(true, true, true, b);
        ok(g.shown && g.open && g.editable && g.reason == null, "考え中でも印 b の CLI の会話は送れる形");
        ok(Conv.canSendBusy(bd, L, L, b, true), "作業中でもそのまま送る（印 b）");
        // 印 b を出し始める前（clisay 1 の前の一覧・この接続でまだ一度も印 b が付いていない）
        Conv.Item o = list("ro", "claude", true).get(0);
        g = open(true, true, true, o);
        ok(g.shown && !g.open && g.editable, "印 b がまだの CLI の会話も欄は出す（書きかけは書ける・送るは押せない）");
        eq(ComposerGate.CLI_LATER(), g.reason, "訳は「今は送れません」");
        ok(!g.reason.contains("閲覧のみ"), "印 b を待つ CLI の会話に「閲覧のみ」を出さない");
        // 一度印 b が付いた接続で外れた（道具の実行待ち）＝預かり
        CliKeep k = new CliKeep();
        k.apply("pcA", 1, 7, list("rob", "claude", true), true);
        List<Conv.Item> w = list("ro", "claude", true);
        k.apply("pcA", 1, 7, w, true);
        ok(w.get(0).cliSay && w.get(0).waiting && !w.get(0).ro, "印 b が外れても送れる会話のまま（1.89.5）");
        g = open(true, true, true, w.get(0));
        ok(g.shown && g.open && g.reason == null, "預かりの形（送信で預かる）");
    }

    /** 許可・質問のフックの問いの間（サーバーが印 a＋l を足し、印 b は外れる）と、印の付け外しの瞬間。 */
    static void hookAsk() {
        Conv.Board bd = new Conv.Board();
        bd.watch(L);
        bd.start(L, 3);
        bd.state(3, "busy");
        Conv.Item raw = list("raol", "claude", false).get(0);
        ok(raw.hookAsk && raw.agent && raw.live && raw.ro, "印 a＋l＋o の係 claude＝フックの問いの間の札");
        ok(!ComposerGate.decide(true, false, false, L, true, true, false, raw).open, "（clisay を言わない受け口は今まで通り閲覧のみ）");
        Conv.Item h = list("raol", "claude", true).get(0);
        ok(!h.ro && h.cliSay && h.waiting && h.live, "clisay の受け口では送れる CLI の会話のまま（預かり・許可のカードは印 l で描く）");
        ComposerGate.Gate g = open(true, true, true, h);
        ok(g.shown && g.open && g.editable && g.reason == null, "問いのカードが出ている間も欄を出す（前は閲覧のみで消えていた）");
        ok(!Conv.canSendBusy(bd, L, L, h, true), "問いの間は cliq でも受け口へ送らない（預かり）");
        ok(Conv.canStop(h, true), "止めるは今まで通り");
        CliKeep k = new CliKeep();
        long t0 = 1_000_000;
        // rob → raol（問い）→ rob（答えた）→ ro（区切り待ち）の並び＝欄は一度も消えない
        String[] seq = {"rob", "raol", "rob", "ro", "raol", "rob"};
        for (String m : seq) {
            List<Conv.Item> l = list(m, "claude", true);
            k.apply("pcA", 1, 9, l, true);
            ComposerGate.Gate s = open(true, true, true, l.get(0));
            ok(s.shown && s.open && s.reason == null, "印が " + m + " の時も欄を出す");
            if (m.equals("raol")) {
                ok(k.hold(L, "続けて", t0), "問いの間に送った文は預かる");
                eq(CliKeep.Step.KEEP, k.step(L, l.get(0), "busy", t0 + 1000), "問いの間は送らず待つ");
            }
            if (m.equals("rob") && k.held(L) != null) {
                eq(CliKeep.Step.SEND, k.step(L, l.get(0), "busy", t0 + 2000), "印 b が戻ったら預かった文を送る");
                k.drop(L);
            }
        }
        // ほかのカードは hookAsk にならない
        ok(!list("ral", "codex", true).get(0).hookAsk, "Codex の CLI の会話（印 l）は違う");
        ok(!list("al", "claude", true).get(0).hookAsk, "電話で始めた Claude の CLI の会話（印 o 無し）は違う");
        Conv.Item agy = list("raol", "gemini", true).get(0);
        ok(!agy.hookAsk && agy.ro, "Antigravity のアプリの許可待ち（係 gemini）は違う（読むだけのまま）");
        ok(open(true, true, true, agy).shown, "読むだけの Antigravity も欄は出す（打てない形）");
    }

    /** つなぎ直し（Tailscale 等）: 切れている間・つないだ直後（印 b の覚えを捨てた）。 */
    static void reconnect() {
        Conv.Item b = list("rob", "claude", true).get(0);
        ComposerGate.Gate g = open(false, false, false, b);
        ok(g.shown && !g.open && g.editable, "切れている間も欄は出す（書きかけは書ける）");
        eq(ComposerGate.OFFLINE(), g.reason, "訳は「PC につながると送れます」");
        CliKeep k = new CliKeep();
        k.apply("pcA", 1, 1, list("rob", "claude", true), true);
        List<Conv.Item> l = list("ro", "claude", true);
        k.apply("pcA", 1, 2, l, true);   // 接続の番が替わった＝覚えを捨てる（以前の決まりのまま）
        ok(l.get(0).ro, "つなぎ直した直後で印 b がまだなら札は読むだけのまま");
        g = open(true, true, true, l.get(0));
        ok(g.shown && g.editable && ComposerGate.CLI_LATER().equals(g.reason), "それでも欄は出す（前は隠れて「閲覧のみ」）");
        g = open(false, true, false, b);
        ok(g.shown && !g.editable && ComposerGate.PC_VIEW_ONLY().equals(g.reason), "会話を送れない PC（convsay を言わない）は打てない欄と訳");
    }

    /** 本当に読むだけの会話（Codex のアプリ等・clisay を言わないサーバーの CLI の会話）。 */
    static void readOnly() {
        Conv.Item cx = list("o", "codex", true).get(0);
        ComposerGate.Gate g = open(true, true, true, cx);
        ok(g.shown && !g.open && !g.editable, "読むだけの Codex の会話は打てない欄（隠さない）");
        eq(Conv.roNote("codex"), g.reason, "訳は今までの「閲覧のみ（…）」");
        Conv.Item old = list("ob", "claude", false).get(0);
        g = open(true, true, false, old);
        ok(g.shown && !g.editable && g.reason.startsWith("閲覧のみ"), "clisay を言わない受け口の CLI の会話は閲覧のみ（打てない欄）");
        eq(g.reason, ComposerGate.roReason(old, false), "送るを押した時の訳も同じ");
        eq(null, ComposerGate.roReason(null, true), "札が無ければ null");
    }

    /** どの印・どのつながりでも、会話を開いている間は欄を隠さない・送れるカードに「閲覧のみ」を出さない。 */
    static void never() {
        String[] marks = {"-", "r", "o", "ro", "ob", "rob", "a", "al", "ral", "aol", "raol", "raolb", "af", "s", "srob"};
        String[] srcs = {"claude", "codex", "gemini", "local"};
        boolean[] tf = {false, true};
        for (String m : marks) for (String s : srcs) for (boolean say : tf) for (boolean sayOk : tf) for (boolean convOk : tf) {
            Conv.Item it = list(m, s, say).get(0);
            ComposerGate.Gate g = open(sayOk, convOk, say, it);
            String w = m + "/" + s + "/clisay " + say + "/convsay " + sayOk + "/conv " + convOk;
            ok(g.shown, "欄を出す: " + w);
            ok(g.open == (g.reason == null), "送れない時だけ訳: " + w);
            if (sayOk && !it.ro) ok(g.open, "送れる札は送れる形: " + w);
            if (it.cliSay) ok(g.reason == null || !g.reason.contains("閲覧のみ"), "送れる CLI の会話に閲覧のみを出さない: " + w);
            // 端末の画面・暗くした画面から戻った時も同じ入力なら同じ形（決めは画面の前の様子を持たない）
            ComposerGate.Gate again = open(sayOk, convOk, say, it);
            ok(again.shown == g.shown && again.open == g.open && again.editable == g.editable
                    && (g.reason == null ? again.reason == null : g.reason.equals(again.reason)), "戻った時も同じ: " + w);
        }
    }

    /** 案内文と下の小さな字。 */
    static void texts() {
        ComposerGate.Gate openG = open(true, true, true, list("rob", "claude", true).get(0));
        eq("CLI の会話へのメッセージ", ComposerGate.hint(openG, "CLI の会話へのメッセージ"), "送れる時はふつうの案内文");
        eq("補足", ComposerGate.note(openG, "補足"), "送れる時はふつうの補足");
        ComposerGate.Gate later = open(true, true, true, list("ro", "claude", true).get(0));
        eq("CLI の会話へのメッセージ", ComposerGate.hint(later, "CLI の会話へのメッセージ"), "書ける欄はふつうの案内文");
        eq(ComposerGate.CLI_LATER(), ComposerGate.note(later, ""), "訳は下の小さな字（打ち始めても消さない）");
        ComposerGate.Gate ro = open(true, true, true, list("o", "codex", true).get(0));
        eq(Conv.roNote("codex"), ComposerGate.hint(ro, "x"), "打てない欄は案内文が訳");
        eq("", ComposerGate.note(ro, "x"), "打てない欄は下の字を出さない（同じ訳を 2 度出さない）");
        for (String r : new String[] {ComposerGate.OFFLINE(), ComposerGate.PC_VIEW_ONLY(), ComposerGate.CLI_LATER()}) {
            ok(r.length() <= 26, "訳は 1 行（26 字まで）: " + r);
        }
    }

    /** 送るボタンを押したが送れない時の理由（つながり→ログイン→添付→送信中→読み込み→答え待ち→考え中→しまった→空）。送れる時は null。 */
    static void sendWhy() {
        io.github.kobaaiapps.waai.core.SendWhy.In x = new io.github.kobaaiapps.waai.core.SendWhy.In();
        eq(null, io.github.kobaaiapps.waai.core.SendWhy.why(x), "送れる時は理由を出さない");
        x.empty = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("送る文がありません"), "欄が空");
        x.busy = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("考え中"), "考え中で預けられない（空より先）");
        x.askWait = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("答え待ち"), "答え待ち");
        x.loading = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("読み込み中"), "読み込み中");
        x.sending = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("送信中"), "送信中");
        x.uploading = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("添付"), "添付の準備中");
        x.loginExpired = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("ログインが切れています"), "ログイン切れ");
        x.link = io.github.kobaaiapps.waai.core.StatusLine.Link.SEEK;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("再接続"), "再接続中");
        x.link = io.github.kobaaiapps.waai.core.StatusLine.Link.DOWN;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("つながっていません"), "PC が切れた");
        x = new io.github.kobaaiapps.waai.core.SendWhy.In();
        x.sayOk = false;
        x.convOk = false;
        eq(ComposerGate.OFFLINE(), io.github.kobaaiapps.waai.core.SendWhy.why(x), "つながり直しの間は欄の訳と同じ");
        x.convOk = true;
        eq(ComposerGate.PC_VIEW_ONLY(), io.github.kobaaiapps.waai.core.SendWhy.why(x), "閲覧のみの受け口");
        x = new io.github.kobaaiapps.waai.core.SendWhy.In();
        x.gone = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("見つかりません"), "しまった会話");
        x = new io.github.kobaaiapps.waai.core.SendWhy.In();
        x.bad = true;
        ok(io.github.kobaaiapps.waai.core.SendWhy.why(x).contains("読めません"), "読めない会話");
        java.util.Set<String> ex = new java.util.HashSet<>(java.util.Arrays.asList("xcli"));
        Conv.Item cx = list("o", "codex", true).get(0);
        ok(io.github.kobaaiapps.waai.core.SendWhy.loginExpired(ex, cx) == "codex".equals(Conv.liveSrc("xcli")), "切れている種類は同じ係の会話だけ");
        ok(!io.github.kobaaiapps.waai.core.SendWhy.loginExpired(null, cx), "知らせが無ければ切れていない");
    }
}
