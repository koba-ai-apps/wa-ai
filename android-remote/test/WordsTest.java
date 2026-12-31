import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.ComposerText;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Side;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.waai.core.Words;

/**
 * 共通の言葉の表（core/Words・PC 版と同じ字）・入力欄の字（core/ComposerText）・
 * 作業中にそのまま送れる会話（Conv.canSendBusy）・サイドバーの作り直しの印（Side.contentSig）の試験（javac と java だけ）。
 */
public class WordsTest {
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

    static Conv.Block blk(long seq, char k, String t) {
        return Conv.block("cb 1 " + seq + " " + k + " 1 " + b64(t));
    }

    public static void main(String[] a) {
        words();
        composer();
        busySend();
        sideSig();
        System.out.println("WordsTest ok（" + n + "）");
    }

    /** #16・#25: PC 版の表（pc-client）と同じ字。 */
    static void words() {
        eq("許可|拒否|今回だけ|いつも|この会話の間", Words.ALLOW() + "|" + Words.DENY() + "|" + Words.ONCE() + "|" + Words.ALWAYS() + "|" + Words.SESSION(), "許可の言葉");
        eq("許可|拒否|今回だけ許可|この会話の間は許可|いつも許可|今回だけ拒否|いつも拒否",
                Words.perm("y") + "|" + Words.perm("n") + "|" + Words.perm("allow_once") + "|" + Words.perm("allow_session") + "|"
                        + Words.perm("allow_always") + "|" + Words.perm("reject_once") + "|" + Words.perm("reject_always"), "ボタンの字");
        eq("x_new", Words.perm("x_new"), "知らない種類はそのまま");
        eq(Words.perm("y"), Conv.permLabel("y"), "Conv.permLabel は表から");
        eq("拒否しました", Words.permDone("n"), "受領（拒否）");
        eq("拒否しました", Words.permDone("reject_always"), "受領（いつも拒否）");
        eq("許可しました", Words.permDone("allow_session"), "受領（許可）");
        eq("エフォート", Words.EFFORT(), "呼び名");
        eq("低|中|高|特高|最大", String.join("|", Words.EFFORT_NAMES), "値");
        eq("高", Words.effort("high"), "high → 高");
        eq("特高", Model.effortName("xhigh"), "Model も表から");
        eq("なし|最小|?|ultra", Words.effort("none") + "|" + Words.effort("minimal") + "|" + Words.effort(null) + "|" + Words.effort("ultra"), "表に無い値");
        ok(Model.EFFORTS == Words.EFFORT_VALUES && Model.EFFORT_NAMES == Words.EFFORT_NAMES, "Model の並びは表そのもの（2 つ持たない）");
        eq("Opus 5.5・高", Model.chip(new Model.Cur(lid(1), "claude-opus-5-5", "high")), "帯の字＝モデル名は頭を大文字・エフォートは値だけ");
        eq("接続済み|再接続中|接続できません", StatusLine.linkWord(StatusLine.Link.UP) + "|" + StatusLine.linkWord(StatusLine.Link.SEEK) + "|"
                + StatusLine.linkWord(StatusLine.Link.DOWN), "接続の言葉");
        eq("変更|キャンセル|もう一度押すと削除", Words.CHANGE() + "|" + Words.CANCEL() + "|" + Words.DELETE_ARMED(), "確かめのボタン");
    }

    static void composer() {
        for (ComposerText.Mode m : ComposerText.Mode.values()) {
            String h = ComposerText.hint(m, "Claude CLI");
            ok(!h.contains("\n") && h.length() <= 22, "案内文は 1 行（22 字まで＝AI の名前の英字を含めて）: " + m + " " + h);
            ok(!h.contains("🎤") && !h.contains("灰色"), "造語を使わない: " + m);
        }
        eq("Claude CLI への最初のメッセージ", ComposerText.hint(ComposerText.Mode.NEW, "Claude CLI"), "新しい会話");
        eq(ComposerText.BUSY_HINT(), ComposerText.hint(ComposerText.Mode.BUSY, null), "作業中");
        eq("", ComposerText.note(ComposerText.Mode.CLI), "補足の無い会話は畳む");
        ok(ComposerText.note(ComposerText.Mode.APP).contains("入力候補"), "Claude のアプリは空で送ると PC の入力候補");
        ok(ComposerText.note(ComposerText.Mode.CLI_SLOW).contains("30 秒"), "古い受け口の CLI は秒数");
        eq("送信", ComposerText.sendLabel(false, false, false, false), "ふだん");
        eq("後で送る", ComposerText.sendLabel(false, false, false, true), "作業中＝断らずに預かる");
        eq("始める", ComposerText.sendLabel(true, false, false, true), "新しい会話");
        eq("預かった文を取り消す", ComposerText.sendLabel(false, true, true, true), "預かり中で欄が空");
        eq("預かった文を差し替える", ComposerText.sendLabel(false, true, false, true), "預かり中で欄に字");
    }

    /** 作業中でもそのまま送るのは印 b の CLI の会話だけ（サーバーが Claude Code の順番待ちへ打つ）。 */
    static void busySend() {
        String A = lid(1), B = lid(2);
        Conv.Board bd = new Conv.Board();
        bd.watch(A);
        bd.start(A, 3);
        bd.state(3, "busy");
        List<Conv.Item> cli = Conv.markCliSay(Conv.sessions("sessions " + A + "," + b64("CLI") + ",1000,ob,-,claude"));
        Conv.Item c = cli.get(0);
        ok(c.cliSay && c.sendMark, "印 b の CLI の会話");
        ok(Conv.canSendBusy(bd, A, A, c), "作業中でもそのまま送る");
        ok(!Conv.canSendBusy(bd, A, B, c), "欄の会話が違えば送らない");
        ok(!Conv.canSendBusy(bd, B, B, c), "見たい会話が札と違えば送らない");
        c.waiting = true;
        ok(!Conv.canSendBusy(bd, A, A, c), "印 b が外れている間は預かり（CliKeep）");
        c.waiting = false;
        List<Conv.Item> app = Conv.sessions("sessions " + A + "," + b64("アプリ") + ",1000,-,-,claude");
        ok(!Conv.canSendBusy(bd, A, A, app.get(0)), "Claude のアプリの会話は後で送る（電話が預かる）");
        ok(!Conv.canSendBusy(bd, A, A, null), "札が無い");
        bd.state(3, "idle");
        ok(!Conv.canSendBusy(bd, A, A, c) && Conv.canSend(bd, A, A), "作業中でなければふつうの送信");
        bd.state(3, "gone");
        ok(!Conv.canSendBusy(bd, A, A, c), "しまった会話へは送らない");
    }

    /** 中身を決める塊だけで作り直しを決める（文・ほかのツールが増えても同じ）。 */
    static void sideSig() {
        List<Conv.Block> b = new ArrayList<>();
        b.add(blk(1, 'u', "お願い"));
        b.add(blk(2, 't', "Edit\ta.txt\n-1\n+2"));
        String s0 = Side.contentSig(b);
        ok(!s0.isEmpty(), "差分の道具は印に入る");
        b.add(blk(3, 'a', "直しました"));
        b.add(blk(4, 't', "Read\tb.txt"));
        eq(s0, Side.contentSig(b), "文・読むだけのツールが増えても同じ（作り直さない）");
        b.add(blk(5, 't', "Write\tc.md\n+# 題"));
        ok(!s0.equals(Side.contentSig(b)), "書いたファイルが増えたら変わる");
        eq("", Side.contentSig(null), "null");
    }
}
