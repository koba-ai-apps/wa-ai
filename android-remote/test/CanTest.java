import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Caps;
import io.github.kobaaiapps.waai.core.CliKeep;
import io.github.kobaaiapps.waai.core.ComposerGate;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Pipe;

/**
 * 会話のカードごとの「できる事」（サーバーの「can &lt;local_id&gt; &lt;語のリスト&gt;」）。
 * 読み手の文法と上限・接続ごとの持ち方（Caps.forget と一緒に忘れる・一覧から消えたカードを捨てる）・Link の関所（caps に clicap の接続だけ・署名）・
 * 使い手（送れる・「/」・モデル・ターミナルで開く・許可・止める・📎）が「印と can が食い違えば厳しい方」・can が無いカードは今のまま・
 * 印と can が一致する（今のサーバー）なら判断が今と同じ事。javac と java だけ。
 */
public class CanTest {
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

    public static void main(String[] a) throws Exception {
        parse();
        store();
        strict();
        legacy();
        waiting();
        link();
        table(a.length > 0 ? a[0] : "..");
        System.out.println("CanTest ok（" + n + "）");
    }

    // ---- 読み手

    static void parse() {
        Can.Row r = Can.parse("can " + L + " send,slash,model,topen,perm,stop,files,via_orca,via_borrow");
        eq(L, r.lid, "local_id");
        eq(9, r.size(), "9 語");
        for (String w : new String[]{"send", "slash", "model", "topen", "perm", "stop", "files", "via_orca", "via_borrow"}) ok(r.has(w), w);
        eq(0, Can.parse("can " + L + " -").size(), "「-」は語が無い");
        ok(!Can.parse("can " + L + " -").has("send"), "語が無ければ send も偽");
        // 知らない語・形の外の語はその語だけ捨てる（＝無し＝偽）。行は捨てない
        r = Can.parse("can " + L + " send,ro,future_word,SEND,a-b,,x" + "y".repeat(20) + ",files");
        eq(2, r.size(), "知らない語・形の外の語を捨てて send と files だけ");
        ok(r.has("send") && r.has("files") && !r.has("ro"), "ro は知らない語（捨てる）");
        eq(1, Can.parse("can " + L + " send,send,send").size(), "重なり");
        eq(1, Can.parse("can " + L + " -,send,-").size(), "「-」は単独の時だけ（他と並べたら形の外で捨てる・send は残る）");
        // 行ごと捨てる
        eq(null, Can.parse(null), "null");
        eq(null, Can.parse("cap " + L + " send"), "頭が can でない");
        eq(null, Can.parse("cans " + L + " send"), "頭が違う");
        eq(null, Can.parse("can"), "欄なし");
        eq(null, Can.parse("can " + L), "語の欄なし");
        eq(null, Can.parse("can " + L + " "), "語の欄が空");
        eq(null, Can.parse("can " + L + " send extra"), "欄が 4 つ");
        eq(null, Can.parse("can  " + L + " send"), "二重の空白（欄が増える）");
        eq(null, Can.parse("can local_xyz send"), "local_id の形の外");
        eq(null, Can.parse("can " + L.toUpperCase() + " send"), "大文字の local_id");
        eq(null, Can.parse("can claude send"), "local_id でない");
        // 1 行 900 字まで
        String head = "can " + L + " ";
        String pad900 = head + "send," + "z".repeat(900 - head.length() - 5);
        eq(900, pad900.length(), "試験の行は 900 字");
        ok(Can.parse(pad900) != null && Can.parse(pad900).has("send"), "900 字ちょうどは通す（知らない語は捨てる）");
        eq(null, Can.parse(pad900 + "z"), "901 字は行ごと捨てる");
    }

    // ---- 持ち方

    static void store() {
        Can.forget();
        eq(0, Can.size(), "初めは空");
        ok(Can.allows(L, Can.SEND), "can が無い札は許す（今のまま）");
        ok(Can.allows(null, Can.SEND), "札が無くても今のまま");
        ok(Can.learnLine("can " + L + " send,files"), "覚える");
        ok(Can.allows(L, Can.SEND) && Can.allows(L, Can.FILES), "言った語は許す");
        ok(!Can.allows(L, Can.SLASH) && !Can.allows(L, Can.MODEL) && !Can.allows(L, Can.TOPEN) && !Can.allows(L, Can.PERM) && !Can.allows(L, Can.STOP),
                "can に無い語は偽");
        ok(!Can.allows(L, "ro") && !Can.allows(L, "nosuch") && !Can.allows(L, null), "知らない語を引いたら偽");
        ok(Can.allows(lid(2), Can.SLASH), "ほかの札（can が無い）は今のまま");
        ok(!Can.learnLine("can xx send") && !Can.learnLine(null) && !Can.learnLine("can " + L + " send extra"), "形の外の行は覚えない");
        ok(Can.learnLine("can " + L + " -"), "上書き（語が無くなった）");
        ok(!Can.allows(L, Can.SEND), "上書きが効く");
        eq(1, Can.size(), "札は 1 つ");
        // 接続が替わる（Caps.forget）と一緒に忘れる
        Caps.learnLine("cap ccli login=claude");
        Caps.forget();
        eq(0, Can.size(), "Caps.forget が can も忘れる");
        ok(Can.allows(L, Can.SEND), "忘れたら今のまま");
        // 覚えるカードの数の上限（一覧の上限と同じ＝proj を言う接続の一覧 300）
        eq(300, Can.MAX_LIDS, "上限は一覧の上限（proj を言う接続の一覧 Conv.MAX_LIST_PROJ・言わない接続は 64 までしか来ない）");
        for (int i = 0; i < Can.MAX_LIDS; i++) ok(Can.learnLine("can " + lid(i + 100) + " send"), "札 " + i);
        eq(Can.MAX_LIDS, Can.size(), "上限の数の札");
        ok(!Can.learnLine("can " + lid(999) + " send"), "上限を越える新しい札は覚えない");
        ok(Can.learnLine("can " + lid(100) + " files"), "覚えている札の上書きは通る");
        ok(!Can.allows(lid(100), Can.SEND) && Can.allows(lid(100), Can.FILES), "上書き");
        // 一覧から消えたカードを捨てる（上限に当たって新しいカードが「can 無し」になるのを防ぐ）。覚えた直後のカードは一覧が後から来るまで残す
        List<Conv.Item> listed = new ArrayList<>();
        listed.add(list(lid(100), "o", "claude", false).get(0));
        Can.retain(listed);
        eq(Can.MAX_LIDS, Can.size(), "覚えた直後の札は 1 回目の見直しでは残す（一覧が後から来ても失わない）");
        Can.retain(listed);
        eq(1, Can.size(), "2 回目の見直しで一覧に無い札を捨てる");
        ok(Can.of(lid(100)) != null, "一覧にある札は残る");
        ok(Can.learnLine("can " + lid(999) + " send"), "空きができれば新しい札も覚える");
        listed.add(list(lid(999), "o", "claude", false).get(0));
        Can.retain(listed);
        Can.retain(listed);
        eq(2, Can.size(), "一覧にある札は残り続ける");
        Can.retain(null);
        eq(2, Can.size(), "null の一覧では捨てない");
        Can.forget();
    }

    // ---- 使い手

    /** 一覧（カード 1 つ・印 marks・担当 src）。say＝clisay のサーバー（Link と同じに markCliSay を通す）。 */
    static List<Conv.Item> list(String id, String marks, String src, boolean say) {
        List<Conv.Item> l = Conv.sessions("sessions " + id + "," + b64("題") + ",1000," + marks + ",-," + src);
        if (l == null) throw new AssertionError("一覧が読めない: " + marks + "/" + src);
        return say ? Conv.markCliSay(l) : l;
    }

    static void can(String words) {
        Can.forget();
        ok(Can.learnLine("can " + L + " " + words), words);
    }

    static Conv.Board busy() {
        return busy(L);
    }

    static Conv.Board busy(String id) {
        Conv.Board bd = new Conv.Board();
        bd.watch(id);
        bd.start(id, 3);
        bd.state(3, "busy");
        return bd;
    }

    static ComposerGate.Gate gate(Conv.Item it) {
        return ComposerGate.decide(true, false, false, L, true, true, true, it);
    }

    /** 厳しい方: 印が真でも can に語が無ければ偽。 */
    static void strict() {
        Can.forget();
        // Claude のアプリの会話（印 -・担当 claude）: 印は全部真
        Conv.Item app = list(L, "-", "claude", false).get(0);
        ok(app.sendOk() && app.pcWin() && app.clipOk(false) && app.slashAllowed(false, false) && app.can(Can.TOPEN) && app.can(Can.MODEL), "can が無ければ今のまま");
        ok(gate(app).open, "欄は出る");
        can("send,slash,model,topen,files");
        ok(app.sendOk() && app.clipOk(false) && app.slashAllowed(false, false) && app.can(Can.TOPEN) && app.can(Can.MODEL), "全部言えば今と同じ");
        ok(gate(app).open && gate(app).reason == null, "欄は出る（訳なし）");
        can("slash,model,topen,files");
        ok(!app.sendOk(), "send が無ければ送れない");
        ComposerGate.Gate g = gate(app);
        ok(g.shown && !g.open && !g.editable, "欄は出したまま打てない形");
        eq(ComposerGate.NO_SEND(), g.reason, "訳は 1 行");
        ok(!g.reason.contains("閲覧のみ"), "閲覧のみとは言わない（受け口が send を言わないだけ）");
        eq(ComposerGate.NO_SEND(), ComposerGate.roReason(app, true), "送るボタンの帯の字も同じ訳");
        ok(app.pcWin() && app.slashAllowed(false, false) && app.clipOk(false), "ほかの語は別（slash・files は言っている）");
        can("send,model,topen,files");
        ok(!app.slashAllowed(false, false) && !app.slashAllowed(true, true, true), "slash が無ければ「/」を出さない");
        ok(app.sendOk() && app.clipOk(false), "send・files は別");
        can("send,slash,model,topen");
        ok(!app.clipOk(false) && !app.clipOk(true), "files が無ければ 📎 を出さない");
        can("send,slash,files,topen");
        ok(!app.can(Can.MODEL) && app.can(Can.TOPEN), "model が無ければモデルを替えられない・topen は別");
        can("send,slash,files,model");
        ok(!app.can(Can.TOPEN) && app.can(Can.MODEL), "topen が無ければターミナルで開けない");
        can("-");
        ok(!app.sendOk() && !app.clipOk(false) && !app.slashAllowed(false, false) && !app.can(Can.MODEL) && !app.can(Can.TOPEN), "語が無ければ全部偽");
        // via_orca・via_borrow は送る道の注記＝送れるかは send だけ
        can("via_orca,via_borrow");
        ok(!app.sendOk(), "via_* だけでは送れない（send が要る）");
        can("send,via_orca");
        ok(app.sendOk(), "send があれば via_* は注記");

        // 印 l の CLI の会話: 許可・止める
        Conv.Item live = list(L, "al", "claude", true).get(0);
        Can.forget();
        ok(live.live && Conv.canPerm(live) && Conv.canStop(live, false), "can が無ければ今のまま（許可の釦・止める）");
        can("send,perm,stop");
        ok(Conv.canPerm(live) && Conv.canStop(live, false), "言えば出す");
        can("send,stop");
        ok(!Conv.canPerm(live) && Conv.canStop(live, false), "perm が無ければ許可の釦を出さない（止めるは別）");
        can("send,perm");
        ok(Conv.canPerm(live) && !Conv.canStop(live, false) && !Conv.canStop(live, true), "stop が無ければ止めるを出さない");
        ok(!Conv.canPerm(null) && !Conv.canStop(null, true), "札が無ければ出さない");
        // 裏の会話（印 b・cliSay）は、サーバーが can に perm を言ったカードだけ許可のカード（言わない・can が無いカードは今まで通り出さない）
        Conv.Item bg = list(L, "ob", "claude", true).get(0);
        Can.forget();
        ok(bg.cliSay && !bg.live && !Conv.canPerm(bg), "裏の会話は can が無ければ許可の釦を出さない（今まで通り）");
        can("send,stop");
        ok(!Conv.canPerm(bg), "can に perm が無ければ出さない");
        can("send,perm,stop");
        ok(Conv.canPerm(bg), "can に perm があれば裏の会話にも許可の釦");
        Can.forget();
        // 印だけが偽なら can が言っても偽（両方真の時だけ真）
        Conv.Item plain = list(L, "-", "claude", true).get(0);
        can("send,perm,stop,slash,files,model,topen");
        ok(!Conv.canPerm(plain) && !Conv.canStop(plain, false), "印 l でなければ can が言っても許可・止めるは出さない");
        Conv.Item ro = list(L, "ro", "codex", false).get(0);
        ok(ro.ro && !ro.sendOk() && !ro.clipOk(true) && !ro.nativeSay(), "閲覧のみは can が send を言っても送れない");
        eq(Conv.roNote("codex"), ComposerGate.roReason(ro, true), "閲覧のみの訳は今まで通り");

        // 送れる Codex・Antigravity のアプリの会話（nativeSay）: send が無ければ送れる会話とは見ない・「/」は slash3 のサーバーと can の slash の両方
        Conv.Item cx = list(L, "o", "codex", false).get(0);
        cx.ro = false;   // サーバーが印 o を外した形（nsay を言うサーバー）
        Can.forget();
        ok(cx.nativeSay() && cx.slashAllowed(false, false, true) && !cx.slashAllowed(false, false, false), "can が無ければ今のまま");
        can("send,slash");
        ok(cx.nativeSay() && cx.slashAllowed(false, false, true), "言えば同じ");
        can("slash");
        ok(!cx.nativeSay() && !cx.slashAllowed(false, false, true), "send が無ければ送れる Codex の会話とは見ない（「/」も出ない）");
        can("send");
        ok(cx.nativeSay() && !cx.slashAllowed(false, false, true), "slash が無ければ「/」は出ない");

        // 作業中の送信（canSendBusy）も send が無ければ偽
        Conv.Item b = list(L, "rob", "claude", true).get(0);
        Conv.Board bd = busy();
        Can.forget();
        ok(Conv.canSendBusy(bd, L, L, b, false, false) && Conv.canSendBusy(bd, L, L, b, true, true), "can が無ければ今のまま");
        can("send");
        ok(Conv.canSendBusy(bd, L, L, b, true, true), "send があれば同じ");
        can("files");
        ok(!Conv.canSendBusy(bd, L, L, b, false, false) && !Conv.canSendBusy(bd, L, L, b, true, true), "send が無ければ作業中の送信も偽");
        Conv.Item lv = list(L, "alb", "claude", true).get(0);
        can("files");
        ok(!Conv.canSendBusy(bd, L, L, lv, true, false), "cliq の送信（印 l）も send が無ければ偽");
        Can.forget();
        ok(Conv.canSendBusy(bd, L, L, lv, true, false), "can が無ければ今のまま（cliq）");
        Can.forget();
    }

    /** 預かり（印 b が外れている間の CLI の会話・フックの問いの間）は「今送る」の主張ではない＝can の send は見ない（今と同じ見た目）。 */
    static void waiting() {
        Can.forget();
        // 一度印 b が付いた会話の印 b が外れた（道具の実行待ち）
        CliKeep k = new CliKeep();
        k.apply("pcA", 1, 7, list(L, "rob", "claude", true), true);
        List<Conv.Item> w = list(L, "ro", "claude", true);
        k.apply("pcA", 1, 7, w, true);
        Conv.Item it = w.get(0);
        ok(it.cliSay && it.waiting && !it.ro, "預かりの形");
        ComposerGate.Gate g = gate(it);
        ok(g.open && g.reason == null, "can が無ければ今と同じ");
        can("files");
        ok(it.sendOk(), "預かりの会話は can の send を見ない");
        g = gate(it);
        ok(g.open && g.reason == null, "欄は今まで通り開く（送信で預かる）");
        // フックの問いの間（印 a＋l＋o）
        List<Conv.Item> h = list(L, "aol", "claude", true);
        ok(h.get(0).hookAsk && h.get(0).waiting && h.get(0).sendOk(), "フックの問いの間も同じ");
        // 印 b も付いていて（waiting でない）can が send を言わない時だけ止める
        Conv.Item b = list(L, "rob", "claude", true).get(0);
        ok(!b.waiting && !b.sendOk(), "印 b の札で can が send を言わなければ止める");
        Can.forget();
    }

    /** 印と can が一致する（今のサーバー）なら、判断は can が無い時と同じ。印と同じだけ言う can から 1 語ずつ外すと、その語の判断だけが偽になる。 */
    static void legacy() {
        String[] srcs = {"claude", "codex", "gemini", "local", "curcli"};
        String[] marks = {"-", "s", "r", "o", "ro", "a", "af", "al", "aol", "alb", "rob", "ob", "b", "sro", "afol"};
        Conv.Board bd = busy();
        int items = 0;
        for (String src : srcs) {
            for (String m : marks) {
                for (int say = 0; say < 2; say++) {
                    for (int mode = 0; mode < 2; mode++) {
                        List<Conv.Item> l;
                        try {
                            l = list(L, m, src, say == 1);
                        } catch (AssertionError e) {
                            continue;   // 形の外の印の並びは読めない
                        }
                        Conv.Item it = l.get(0);
                        if (mode == 1) {   // 一度送れた会話の印 b が外れた形
                            CliKeep k = new CliKeep();
                            k.apply("pcA", 1, 7, list(L, "rob", "claude", true), true);
                            k.apply("pcA", 1, 7, l, true);
                            it = l.get(0);
                        }
                        items++;
                        Can.forget();
                        String base = vec(it, bd);
                        // 印と同じだけ言う can（サーバーが印と同じ判断で出した形）
                        List<String> words = new ArrayList<>();
                        if (it.sendOk()) words.add("send");
                        boolean slash = false, stop = false, files = it.clipOk(true) || it.clipOk(false);
                        for (int i = 0; i < 8; i++) slash |= it.slashAllowed((i & 1) != 0, (i & 2) != 0, (i & 4) != 0);
                        stop = Conv.canStop(it, true) || Conv.canStop(it, false);
                        if (slash) words.add("slash");
                        if (stop) words.add("stop");
                        if (files) words.add("files");
                        if (it.live) words.add("perm");
                        words.add("model");
                        words.add("topen");
                        can(words.isEmpty() ? "-" : String.join(",", words));
                        eq(base, vec(it, bd), "印と can が一致すれば判断は同じ: " + src + "/" + m + "/" + say + "/" + mode);
                        // 1 語ずつ外す＝その語の判断だけが偽になる
                        for (String drop : words) {
                            List<String> rest = new ArrayList<>(words);
                            rest.remove(drop);
                            can(rest.isEmpty() ? "-" : String.join(",", rest));
                            String got = vec(it, bd);
                            ok(!got.equals(base) || dropIsInvisible(it, drop), "語を外せば判断が変わる: " + src + "/" + m + "/" + drop);
                            eq(without(base, drop), without(got, drop), "ほかの語の判断は変わらない: " + src + "/" + m + "/" + drop);
                        }
                    }
                }
            }
        }
        ok(items > 100, "十分な数の札で確かめた（" + items + "）");
        Can.forget();
    }

    /** 外しても判断が変わらない語＝預かり（waiting）のカードの send（今送るの主張ではない＝can の send は見ない）。 */
    static boolean dropIsInvisible(Conv.Item it, String drop) {
        return "send".equals(drop) && it.waiting;
    }

    /** 判断の一覧の字。「語:値」を「;」でつなぐ（語ごとに外して比べられる形）。 */
    static String vec(Conv.Item it, Conv.Board bd) {
        StringBuilder sb = new StringBuilder();
        ComposerGate.Gate g = gate(it);
        sb.append("send:").append(it.sendOk()).append('/').append(g.shown).append('/').append(g.open).append('/').append(g.editable).append('/').append(g.reason)
                .append('/').append(ComposerGate.roReason(it, true)).append('/').append(it.nativeSay())
                .append('/').append(Conv.canSendBusy(bd, it.lid, it.lid, it, false, false)).append('/').append(Conv.canSendBusy(bd, it.lid, it.lid, it, true, false))
                .append('/').append(Conv.canSendBusy(bd, it.lid, it.lid, it, true, true));
        sb.append(";slash:");
        for (int i = 0; i < 8; i++) sb.append(it.slashAllowed((i & 1) != 0, (i & 2) != 0, (i & 4) != 0) ? '1' : '0');
        sb.append(";stop:").append(Conv.canStop(it, true)).append('/').append(Conv.canStop(it, false));
        sb.append(";files:").append(it.clipOk(true)).append('/').append(it.clipOk(false));
        sb.append(";perm:").append(Conv.canPerm(it));
        sb.append(";model:").append(it.can(Can.MODEL));
        sb.append(";topen:").append(it.can(Can.TOPEN));
        return sb.toString();
    }

    /** vec から、その語の部分を除いた字（送れる Codex の会話の「/」は send にも頼る＝send を外す時は slash の部分も除く）。 */
    static String without(String v, String word) {
        List<String> out = new ArrayList<>();
        for (String s : v.split(";")) {
            if (!s.startsWith(word + ":") && !(word.equals("send") && s.startsWith("slash:"))) out.add(s);
        }
        return String.join(";", out);
    }

    // ---- サーバーの一本の表（pc-remote/testdata/can_table.tsv）

    /** 表の判断の一覧（vec のうち、model はサーバーの legacy_model・「/」はサーバーの legacy_slash・topen は今の「全部のカードにボタン」で置き換える）。 */
    static String judge(Conv.Item it, Conv.Board bd, boolean legacyModel, boolean legacySlash) {
        List<String> out = new ArrayList<>();
        boolean open = gate(it).open;   // 「/」と 📎 は入力欄が開いている時だけ出る（RemoteActivity の show＝gate.open）＝閉じているカードでは判断が「出ない」で同じ
        for (String s : vec(it, bd).split(";")) {
            if (s.startsWith("model:") || s.startsWith("topen:")) continue;
            if (s.startsWith("slash:") && !legacySlash) s = "slash:00000000";   // 「/」の一覧はサーバーが返すカードだけ（slashListed）
            out.add(!open && (s.startsWith("slash:") || s.startsWith("files:")) ? s.substring(0, s.indexOf(':') + 1) + "hidden" : s);
        }
        out.add("model:" + (legacyModel && it.can(Can.MODEL)));   // modelCanSet: サーバーの cm の答え（legacy_model）AND can の model
        out.add("topen:" + it.can(Can.TOPEN));   // 今は全部のカードに「ターミナルで開く」のボタン（サーバーが caps topen を言えば）＝can が無ければ真
        return String.join(";", out);
    }

    /**
     * can で今と見た目が変わる事を許す物（改善寄りで報告済み・key は judge の語）。これ以外は落とす。
     * topen: ターミナルで続けられないカード（Antigravity のアプリ・Orca・Wa-Ai が起こした ACP の会話）には「ターミナルで開く」のボタンを出さない（今は出して、押すとサーバーが断る）。
     * stop: 止められないカード（Antigravity のアプリの許可待ち・Orca の Codex の会話の許可待ち〈サーバーの stop は idle を返すだけ＝Orca の画面で止める〉・clisay を持たないサーバーのフックの問い中の裏の会話）には止めるボタンを出さない（今は印 l だけで出して、押すとサーバーが断る）。
     */
    static boolean knownChange(String row, String key) {
        String kind = row.substring(0, row.indexOf('|'));
        if (key.equals("topen")) return kind.equals("agy_ro") || kind.equals("orca") || kind.equals("live_acp") || kind.equals("agy_perm");
        if (key.equals("stop")) return kind.equals("agy_perm") || kind.equals("orcacx_perm") || kind.equals("cli_resume") || kind.equals("cli_orcaterm") || row.startsWith("bg_hook|clisay=0|");   // cli_resume＝止まっている Claude の CLI の会話（送ると起こし直す＝動いていないので止めるボタンは出さない）・cli_orcaterm＝Orca のターミナルの中の対話の会話（送ると orca terminal send で打ち込む＝止めるボタンは出さない）
        return false;
    }

    /**
     * サーバーの試験が書き出した、カードの種類 × 印 × caps → can の行の表を読み、「can あり」と「can 無し（今のまま）」で全部の判断が一致するかを確かめる。
     * 一致しない物は knownChange（改善寄りで報告済みの変化）だけが許される＝それ以外は今の見た目が変わる所なので落とす。
     */
    static void table(String root) throws Exception {
        java.io.File f = new java.io.File(root, "pc-remote/testdata/can_table.tsv");
        List<String> lines = java.nio.file.Files.readAllLines(f.toPath(), StandardCharsets.UTF_8);
        int rows = 0;
        java.util.TreeMap<String, java.util.TreeSet<String>> changed = new java.util.TreeMap<>();
        java.util.TreeSet<String> kinds = new java.util.TreeSet<>();
        for (String line : lines) {
            if (line.isEmpty() || line.startsWith("#")) continue;
            String[] c = line.split("\t", -1);
            eq(6, c.length, "表の行は 6 列: " + line);
            Can.forget();
            List<Conv.Item> l = Conv.sessions(c[2]);
            ok(l != null && l.size() == 1, "表の sessions の行を読む: " + c[0]);
            if (c[1].equals("1")) Conv.markCliSay(l);
            Conv.Item it = l.get(0);
            Conv.Board bd = busy(it.lid);
            boolean legacyModel = c[4].equals("1"), legacySlash = c[5].equals("1");
            String[] base = judge(it, bd, legacyModel, legacySlash).split(";");
            ok(Can.learnLine(c[3]), "表の can の行を読む: " + c[0]);
            eq(it.lid, Can.parse(c[3]).lid, "can と sessions は同じ札: " + c[0]);
            String[] got = judge(it, bd, legacyModel, legacySlash).split(";");
            eq(base.length, got.length, "判断の数: " + c[0]);
            for (int i = 0; i < base.length; i++) {
                eq(base[i].substring(0, base[i].indexOf(':')), got[i].substring(0, got[i].indexOf(':')), "判断の並び");
                if (!base[i].equals(got[i])) {
                    String key = base[i].substring(0, base[i].indexOf(':'));
                    changed.computeIfAbsent(c[0], k -> new java.util.TreeSet<>()).add(key + " [" + base[i].substring(key.length() + 1) + " -> " + got[i].substring(key.length() + 1) + "]");
                    ok(knownChange(c[0], key), "can で今と見た目が変わる（改善寄りと報告済みの物ではない）: " + c[0] + " " + base[i] + " -> " + got[i]);
                }
            }
            rows++;
            kinds.add(c[0].substring(0, c[0].indexOf('|')));
        }
        ok(rows >= 100 && kinds.size() >= 13, "表の行・札の種類が十分（" + rows + "・" + kinds.size() + "）");
        System.out.println("CanTest 表: " + rows + " 行・" + kinds.size() + " 種類・can で変わる判断 " + changed.size() + " 行");
        if (System.getenv("CAN_TABLE_REPORT") != null) {
            for (java.util.Map.Entry<String, java.util.TreeSet<String>> e : changed.entrySet()) System.out.println("  変わる: " + e.getKey() + " " + e.getValue());
        }
        Can.forget();
    }

    // ---- Link の関所

    static class Cans {
        final List<String> got = new ArrayList<>();

        synchronized void add(String b) {
            got.add(b);
        }

        synchronized String text() {
            return got.toString();
        }
    }

    static void waitGot(Cans c, int want) throws InterruptedException {
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (c) {
                if (c.got.size() >= want) return;
            }
            Thread.sleep(10);
        }
    }

    /** caps に clicap の接続だけ can を受ける・署名の合わない行は切る・clilive が無ければ読まない。 */
    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 33);
        final String nonce = "301112131415161718191a1b1c1d1e2f";
        final Cans cans = new Cans();
        Link.Listener ll = new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
            public void cliCan(String body) {
                cans.add(body);
            }
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        // 1) clicap を言うサーバー
        Link link = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        NewCoreTest.upPipe(link, cur, fromPhone, key, nonce, "caps clilive cliacp clicap");
        ok(link.cliCapOk(), "caps の clicap を読む");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(NewCoreTest.signedLine(key, nonce, "can " + L + " send,slash"));
        w.write(NewCoreTest.signedLine(key, nonce, "can " + lid(2) + " -"));
        cur[0].feed(w.toByteArray());
        waitGot(cans, 2);
        eq(Arrays.asList("can " + L + " send,slash", "can " + lid(2) + " -").toString(), cans.text(), "can の行を署名を外して渡す");
        link.stop();
        // 2) 古いサーバー（clicap を言わない）: can の行が来ても使わない
        cans.got.clear();
        Link link2 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link2, cur, fromPhone, key, nonce, "caps clilive cliacp");
        ok(!link2.cliCapOk(), "caps に無い（古い受け口）は false");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, "can " + L + " send"));
        Thread.sleep(200);
        eq("[]", cans.text(), "clicap を言わない接続の can は使わない");
        link2.stop();
        // 3) clilive が無ければ読まない
        Link link3 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link3, cur, fromPhone, key, nonce, "caps clicap");
        ok(!link3.cliCapOk(), "clilive が無ければ読まない");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, "can " + L + " send"));
        Thread.sleep(200);
        eq("[]", cans.text(), "clilive が無い接続の can は使わない");
        link3.stop();
        // 4) 署名の合わない can は切る（BADKEY）
        cans.got.clear();
        Link link4 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link4, cur, fromPhone, key, nonce, "caps clilive clicap");
        cur[0].feed(("can " + L + " send 0000000000000000000000000000000000000000000000000000000000000000\n").getBytes(StandardCharsets.UTF_8));
        NewCoreTest.waitFor(link4, Link.State.BADKEY, "署名の合わない can は切る");
        eq("[]", cans.text(), "合わない行は渡さない");
        link4.stop();
        Can.forget();
    }
}
