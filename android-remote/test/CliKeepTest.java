import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.CliKeep;
import io.github.kobaaiapps.waai.core.Conv;

/**
 * CLI の会話の「送れる」の覚え（印 b が外れても入力欄を出し続ける）と、
 * 送れない間の文の預かり（印 b が付いたら送る・10 分で欄へ戻す・接続が替わったら捨てる）の試験（javac と java だけ）。
 */
public class CliKeepTest {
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

    public static void main(String[] a) {
        keep();
        qb();
        System.out.println("CliKeepTest ok（" + n + "）");
    }

    /** 一覧（lid(1) だけ・印 marks）を markCliSay したカード。 */
    static List<Conv.Item> one(String marks) {
        return Conv.markCliSay(Conv.sessions("sessions " + lid(1) + "," + b64("CLI の会話") + ",1000," + marks + ",-,claude"));
    }

    /**
     * 考え中でも送ってよい裏の会話。印 b が今無い担当 claude の CLI の会話は、can が send をはっきり言う・または一度は印 b が付いた時、
     * スマホが預からない送れるカード（cliQb）になる＝考え中でも入力欄を開けてサーバーへすぐ送る（Claude Code が預かって作業の区切りで読む）。言わないサーバー・裏でない CLI の会話は今のまま。
     */
    static void qb() {
        final String L = lid(1);
        io.github.kobaaiapps.waai.core.Can.forget();
        // can が send を言う（印 b が一度も付いていない考え中の裏の会話）
        ok(io.github.kobaaiapps.waai.core.Can.learnLine("can " + L + " send,stop"), "can を覚える");
        List<Conv.Item> l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("裏の会話") + ",1000,o,-,claude"), true);
        ok(l.get(0).cliQb && l.get(0).cliSay && !l.get(0).ro && !l.get(0).waiting && !l.get(0).sendMark, "cliqb の受け口: 考え中でも送れる札");
        ok(l.get(0).sendOk() && !l.get(0).pcWin(), "送れる・Claude のアプリの窓の機能は出さない");
        // 言わないサーバーは今のまま
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("裏の会話") + ",1000,o,-,claude"), false);
        ok(l.get(0).ro && !l.get(0).cliQb && !l.get(0).cliSay, "cliqb を言わない受け口は閲覧のみのまま");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("裏の会話") + ",1000,o,-,claude"));
        ok(l.get(0).ro && !l.get(0).cliQb, "引数なしの markCliSay も今まで通り");
        // can が send を言わない（裏でない CLI の会話）・can がまだ来ていない・別の担当・印 l の会話・フックの問いの間は対象外
        io.github.kobaaiapps.waai.core.Can.forget();
        ok(io.github.kobaaiapps.waai.core.Can.learnLine("can " + L + " slash,stop"), "can（send なし）");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,claude"), true);
        ok(l.get(0).ro && !l.get(0).cliQb, "can が send を言わない＝裏でない CLI の会話は閲覧のみ");
        io.github.kobaaiapps.waai.core.Can.forget();
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,claude"), true);
        ok(l.get(0).ro && !l.get(0).cliQb, "can がまだ来ていない間は今まで通り（裏の会話か分からない）");
        io.github.kobaaiapps.waai.core.Can.learnLine("can " + L + " send");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,codex"), true);
        ok(l.get(0).ro && !l.get(0).cliQb, "別の係には出さない");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,al,-,claude"), true);
        ok(!l.get(0).cliQb && l.get(0).live, "印 l の会話（電話で始めた CLI）には出さない");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,aol,-,claude"), true);
        ok(l.get(0).hookAsk && l.get(0).waiting && !l.get(0).cliQb, "許可・問いの画面が出ている間（フックの問い）は預かり＝打たない");
        // 一度でも印 b が付いた会話: 外れても cliqb のサーバーなら預かり（waiting）にせず送れるカードのまま・言わないサーバーは今まで通り預かり
        io.github.kobaaiapps.waai.core.Can.forget();
        CliKeep k = new CliKeep();
        k.apply("pcA", 0, 5, one("ob"), true, true);
        l = one("o");
        k.apply("pcA", 0, 5, l, true, true);
        ok(l.get(0).cliQb && l.get(0).cliSay && !l.get(0).waiting && !l.get(0).ro, "cliqb: 印 b が外れても預からず送れる札");
        k = new CliKeep();
        k.apply("pcA", 0, 5, one("ob"), true);
        l = one("o");
        k.apply("pcA", 0, 5, l, true);
        ok(l.get(0).waiting && !l.get(0).cliQb, "cliqb を言わない受け口は今まで通り預かり（待ち）");
        // 考え中の送信はスマホで預からずにすぐ送る（canSendBusy）・can が send を言わなければ偽
        Conv.Board bd = new Conv.Board();
        bd.watch(L);
        bd.start(L, 3);
        bd.state(3, "busy");
        io.github.kobaaiapps.waai.core.Can.forget();
        io.github.kobaaiapps.waai.core.Can.learnLine("can " + L + " send");
        l = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,claude"), true);
        ok(Conv.canSendBusy(bd, L, L, l.get(0)), "考え中でもすぐ送る");
        Conv.Item plain = Conv.markCliSay(Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,claude"), false).get(0);
        ok(!Conv.canSendBusy(bd, L, L, plain), "言わない受け口は今まで通り（閲覧のみ＝送れない）");
        // later の訳: 作業の区切りで読まれます
        eq("作業の区切りで読まれます", Conv.cliSayNote("later"), "later の字");
        io.github.kobaaiapps.waai.core.Can.forget();
    }

    /** 送れる会話の覚え（印 b が外れても入力欄を出し続ける）・送れない間の預かり。 */
    static void keep() {
        final String L = lid(1);
        CliKeep k = new CliKeep();
        long t0 = 1_000_000;
        // 覚え: 印 b が付いた → 外れても入力欄（cliSay・閲覧のみでない）を出し続ける
        List<Conv.Item> l = one("ob");
        eq(0, k.apply("pcA", 0, 5, l, true).size(), "最初の一覧");
        ok(l.get(0).cliSay && !l.get(0).waiting && !l.get(0).ro, "印 b が付いている間は今まで通り（待ちではない）");
        ok(k.kept(L), "印 b が付いた会話は覚える");
        l = one("o");
        k.apply("pcA", 0, 5, l, true);
        ok(l.get(0).cliSay && l.get(0).waiting && !l.get(0).ro && !l.get(0).sendMark, "印 b が外れても入力欄を出し続ける（待ち）");
        ok(!l.get(0).pcWin(), "Claude のアプリの窓の機能は出さない・📎「/」は送れる会話と同じ");
        ok(l.get(0).clipOk(true) && l.get(0).slashAllowed(false, true), "📎・「/」も出し続ける");
        ok(l.get(0).slashAllowed(false, true, false) && !l.get(0).slashAllowed(true, false, true), "待ちの会話も印 b と同じに「/」の一覧を頼める（clisay2 の受け口だけ・印 b の有無は見ない）");
        io.github.kobaaiapps.waai.core.Slash.Got none = io.github.kobaaiapps.waai.core.Slash.parse("slash " + lid(1) + " - -");
        ok(none != null && none.items != null && none.items.isEmpty() && none.sig == null, "「- -」（まだ無い）は空の一覧で印が無い＝出さず、聞き直しで届くまで待つ");
        l = one("rob");
        k.apply("pcA", 0, 5, l, true);
        ok(l.get(0).cliSay && !l.get(0).waiting, "また付けば待ちを外す（覚えは残る）");
        // 一度も付かない会話・別の担当・スマホで始めた会話・Claude のアプリのウィンドウには出さない
        k = new CliKeep();
        l = one("o");
        k.apply("pcA", 0, 5, l, true);
        ok(l.get(0).ro && !l.get(0).cliSay && !l.get(0).waiting, "印 b が一度も付かない会話（対話の会話など）は閲覧のみのまま");
        ok(!k.kept(L), "覚えない");
        k.apply("pcA", 0, 5, one("ob"), true);
        List<Conv.Item> cx = Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,codex");
        k.apply("pcA", 0, 5, cx, true);
        ok(cx.get(0).ro && !cx.get(0).cliSay, "別の係の札には出さない");
        k.apply("pcA", 0, 5, one("ob"), true);
        l = Conv.sessions("sessions " + L + "," + b64("t") + ",1000,al,-,claude");
        k.apply("pcA", 0, 5, l, true);
        ok(!l.get(0).cliSay && l.get(0).live, "電話で始めた CLI の会話（印 l）には出さない");
        // 一覧から消えた（済んだ）会話は覚えを捨てる＝戻ってきても印 b が付くまで出さない
        k.apply("pcA", 0, 5, one("ob"), true);
        k.apply("pcA", 0, 5, new ArrayList<Conv.Item>(), true);
        ok(!k.kept(L), "一覧から消えた会話の覚えは捨てる");
        l = one("o");
        k.apply("pcA", 0, 5, l, true);
        ok(l.get(0).ro && !l.get(0).cliSay, "戻ってきた会話は印 b が付くまで閲覧のみ");
        // 接続・PC・道が替わったら捨てる
        k.apply("pcA", 0, 5, one("ob"), true);
        l = one("o");
        k.apply("pcA", 0, 6, l, true);
        ok(l.get(0).ro && !l.get(0).cliSay, "接続の番が替わったら覚えを捨てる");
        k.apply("pcA", 0, 6, one("ob"), true);
        l = one("o");
        k.apply("pcB", 0, 6, l, true);
        ok(l.get(0).ro && !l.get(0).cliSay, "PC を替えたら覚えを捨てる");
        k.apply("pcB", 0, 6, one("ob"), true);
        l = one("o");
        k.apply("pcB", 1, 6, l, true);
        ok(l.get(0).ro && !l.get(0).cliSay, "道が替わったら覚えを捨てる");
        k.apply("pcB", 1, 6, one("ob"), true);
        l = Conv.sessions("sessions " + L + "," + b64("t") + ",1000,o,-,claude");
        k.apply("pcB", 1, 6, l, false);
        ok(l.get(0).ro && !l.get(0).cliSay && !k.kept(L), "clisay を言わない受け口では出さない（覚えも捨てる）");

        // 預かり: 1 会話に 1 つ・上書きは replace・印 b が付いたら SEND
        k = new CliKeep();
        k.apply("pcA", 0, 5, one("ob"), true);
        l = one("o");
        k.apply("pcA", 0, 5, l, true);
        Conv.Item w = l.get(0);
        eq(CliKeep.Step.NONE, k.step(L, w, "idle", t0), "預かりが無ければ何もしない");
        ok(!k.holding(), "預かりは無い");
        ok(k.hold(L, "あとでお願い", t0), "預かる");
        ok(k.holding() && "あとでお願い".equals(k.held(L).text), "預かった文");
        ok(!k.hold(L, "別の文", t0 + 1) && "あとでお願い".equals(k.held(L).text), "1 会話に 1 つ＝預かり済みの会話へ hold は重ねない");
        ok(!k.hold(lid(9), "", t0) && k.held(lid(9)) == null, "空の文は預からない");
        eq(CliKeep.Step.KEEP, k.step(L, w, "busy", t0 + 1000), "印 b が外れている間は待つ");
        eq(CliKeep.Step.KEEP, k.step(L, null, null, t0 + 1000), "一覧に無い・板を見ていない間も待つ");
        ok(k.replace(L, "差し替えた文", t0 + 5000) && "差し替えた文".equals(k.held(L).text), "差し替え");
        ok(!k.replace(lid(9), "x", t0), "預かりの無い会話は差し替えない");
        l = one("ob");
        k.apply("pcA", 0, 5, l, true);
        eq(CliKeep.Step.SEND, k.step(L, l.get(0), "idle", t0 + 6000), "印 b が付いたらすぐ送る");
        eq(CliKeep.Step.SEND, k.step(L, l.get(0), "busy", t0 + 6000), "考え中でも印 b が付けば送る（受け口が判定する）");
        ok(k.drop(L) != null && !k.holding() && k.held(L) == null, "送ったら預かりを外す");
        eq(CliKeep.Step.NONE, k.step(L, l.get(0), "idle", t0 + 7000), "外した後は何もしない");
        eq(null, k.drop(L), "二重に外さない");

        // 10 分で戻す・しまった／読めない会話は戻す
        k.hold(L, "待つ文", t0);
        w = one("o").get(0);
        eq(CliKeep.Step.KEEP, k.step(L, w, "busy", t0 + CliKeep.HOLD_MAX_MS), "10 分ちょうどまでは待つ");
        eq(CliKeep.Step.BACK, k.step(L, w, "busy", t0 + CliKeep.HOLD_MAX_MS + 1), "10 分たっても付かなければ欄へ戻す");
        eq(10 * 60 * 1000L, CliKeep.HOLD_MAX_MS, "10 分");
        eq(CliKeep.Step.BACK, k.step(L, w, "gone", t0 + 1), "しまった会話は戻す");
        eq(CliKeep.Step.BACK, k.step(L, w, "bad", t0 + 1), "読めない会話は戻す");
        ok(k.replace(L, "新しい文", t0 + 500_000), "差し替えると数え直す");
        eq(CliKeep.Step.KEEP, k.step(L, w, "busy", t0 + 500_000 + CliKeep.HOLD_MAX_MS), "差し替えから 10 分");
        eq("送れませんでした（PC の会話が作業中のまま）", CliKeep.GIVE_UP_NOTE(), "戻す時の字");
        eq("作業の区切りを待っています。送れるようになったらすぐ送ります", CliKeep.WAIT_NOTE(), "預かっている間の字");

        // 接続が替わったら預かりも捨てる（捨てた預かりを返す＝書きかけへ戻す）
        k = new CliKeep();
        k.apply("pcA", 0, 5, one("ob"), true);
        k.hold(L, "預かった", t0);
        k.hold(lid(2), "別の会話の預かり", t0);
        eq(0, k.apply("pcA", 0, 5, one("o"), true).size(), "同じ接続では捨てない");
        List<CliKeep.Held> lost = k.apply("pcA", 0, 6, one("o"), true);
        eq(2, lost.size(), "接続が替わったら預かりを全部返す");
        eq("pcA", lost.get(0).pc, "どの PC の預かりか");
        eq(L, lost.get(0).lid, "どの会話か");
        eq("預かった", lost.get(0).text, "文");
        ok(!k.holding() && !k.kept(L), "預かりも覚えも空");
        k.hold(L, "x", t0);
        eq(1, k.apply("pcB", 0, 6, one("o"), true).size(), "PC を替えても返す");
        k.hold(L, "y", t0);
        eq(1, k.apply("pcB", 0, 6, one("o"), false).size(), "clisay を言わなくなっても返す");
        k.hold(L, "z", t0);
        eq(1, k.clear().size(), "clear も返す");
        ok(!k.holding(), "clear で空");

        // 欄へ戻す字・差し替えの 2 回押し
        eq("文", CliKeep.back("文", ""), "欄が空ならそのまま戻す");
        eq("文", CliKeep.back("文", "  "), "欄が空白だけでも");
        eq("文 続き", CliKeep.back("文", "続き"), "欄に書きかけがあれば預かった文の後ろに足す");
        eq(0, CliKeep.arm(0, 5000), "1 回目");
        eq(1, CliKeep.arm(1000, 1399), "0.4 秒未満は無視");
        eq(2, CliKeep.arm(1000, 1400), "0.4 秒たてば決める");
        eq(2, CliKeep.arm(1000, 4000), "3 秒までは決める");
        eq(0, CliKeep.arm(1000, 4001), "3 秒を過ぎたら 1 回目に戻る");
    }
}
