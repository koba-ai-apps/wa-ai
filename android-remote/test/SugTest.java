import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Sug;

/**
 * （Wa-Ai の選択ボタンと AI の候補・段①「台本」・段②「AI の候補」＝cli sug の元 ai）の試験（javac と java だけ）: サーバーの「cli sug」の読み（壊れた行・4 件超・40 字超・形の外）・
 * 候補の持ち方（番・消す・送信と新しいユーザーの塊・会話の切り替え）・出し分け（caps の sug・can の sug・欄が空・変換中・低いパネル）・
 * 「sugv」の送り分け（言う値・接続ごとに 1 回・値が替わった時・caps の sug が無いサーバーへは送らない）・Link の caps と受け渡し（署名違いは切る）。
 * 段④（候補が出ない訳・caps sugw・sugv 2・cli sgw）: 行の読み・語から画面の文・持ち方・出し分け・sugv 2 の送り分け・Link の caps と受け渡し。
 */
public class SugTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want [" + want + "] got [" + got + "]");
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

    static final String A = lid(1), B = lid(2);

    static String pick(String lid, int seq, String... items) {
        return line("pick", lid, seq, items);
    }

    static String ai(String lid, int seq, String... items) {
        return line("ai", lid, seq, items);
    }

    static String line(String src, String lid, int seq, String... items) {
        StringBuilder s = new StringBuilder("cli sug " + lid + " " + seq + " " + src + " ");
        for (int i = 0; i < items.length; i++) s.append(i > 0 ? "," : "").append(b64(items[i]));
        return s.toString();
    }

    public static void main(String[] a) throws Exception {
        parseOk();
        parseBad();
        aiLines();
        store();
        aiStore();
        armedShown();
        speak();
        viewDue();
        whyParse();
        whyText();
        whyStore();
        whyFloor();
        whyShown();
        whyView();
        gate();
        whyGate();
        link();
        whyLink();
        System.out.println("SugTest ok（" + n + "）");
    }

    static void parseOk() {
        Sug.Got g = Sug.parse(pick(A, 7, "はい"));
        ok(g != null, "1 件");
        eq(A, g.lid, "lid");
        eq(7L, g.seq, "通し");
        eq(Arrays.asList("はい"), g.items, "中身");
        g = Sug.parse(pick(A, 0, "A にする", "B にする", "やめる", "あとで"));
        eq(4, g.items.size(), "4 件は通る");
        eq("あとで", g.items.get(3), "並びはそのまま");
        eq(Arrays.asList("はい", "いいえ"), Sug.parse(pick(A, 1, "はい", "いいえ", "はい")).items, "同じ字の重なりは先の 1 つだけ");
        eq(Arrays.asList("はい"), Sug.parse(pick(A, 1, "  はい \u3000")).items, "前後の空白（全角も）は落とす");
        eq(Arrays.asList("1", "2"), Sug.parse(pick(A, 999999999, "1", "2")).items, "通しは 9 桁まで");
        ok(Sug.parse(pick(A, 1, "あ".repeat(40))) != null, "40 字ちょうどは通る");
        ok(Sug.parse(pick(A, 1, "😀".repeat(40))) != null, "絵文字 40 字（UTF-16 では 80）も字数で数える");
        eq("😀 OK", Sug.parse(pick(A, 1, "😀 OK")).items.get(0), "絵文字・英字");
        Sug.Got c = Sug.parse("cli sug " + A + " 3 - -");
        ok(c != null && c.items.isEmpty() && c.seq == 3, "「- -」は消す");
        eq(Arrays.asList("x"), Sug.parse("cli sug " + A + " 3 pick " + b64("x")).items, "base64url（詰め物なし）");
    }

    static void parseBad() {
        ok(Sug.parse(null) == null, "null");
        ok(Sug.parse("") == null, "空");
        ok(Sug.parse("cli sug") == null, "欄が足りない");
        ok(Sug.parse(pick(A, 1, "はい") + " x") == null, "欄が多い");
        ok(Sug.parse("cli draft " + A + " 1 pick " + b64("はい")) == null, "別の行（draft）とは読み違えない");
        ok(Sug.parse("cli sugx " + A + " 1 pick " + b64("はい")) == null, "別の語");
        ok(Sug.parse("sug " + A + " 1 pick " + b64("はい")) == null, "cli が無い");
        ok(Sug.parse("cli sug local_xyz 1 pick " + b64("はい")) == null, "lid の形の外");
        ok(Sug.parse("cli sug " + A.toUpperCase() + " 1 pick " + b64("はい")) == null, "lid は小文字");
        for (String sq : new String[]{"-1", "a", "", "1.5", "1234567890", "０１"}) ok(Sug.parse("cli sug " + A + " " + sq + " pick " + b64("はい")) == null, "通しの形の外 [" + sq + "]");
        ok(Sug.parse("cli sug " + A + " 1 AI " + b64("はい")) == null, "種類は小文字（AI は読まない）");
        ok(Sug.parse("cli sug " + A + " 1 gen " + b64("はい")) == null, "知らない種類（段③で足す語）は行ごと捨てる");
        ok(Sug.parse("cli sug " + A + " 1 PICK " + b64("はい")) == null, "種類は小文字");
        ok(Sug.parse("cli sug " + A + " 1 pick -") == null, "pick の中身が「-」");
        ok(Sug.parse("cli sug " + A + " 1 - " + b64("はい")) == null, "「-」の種類に中身");
        ok(Sug.parse("cli sug " + A + " 1 pick ") == null, "中身が空");
        ok(Sug.parse("cli sug " + A + " 1 pick " + b64("はい") + ",") == null, "末尾のコンマ（空の件）");
        ok(Sug.parse("cli sug " + A + " 1 pick ," + b64("はい")) == null, "先頭のコンマ（空の件）");
        // 4 件超・40 字超
        ok(Sug.parse(pick(A, 1, "a", "b", "c", "d", "e")) == null, "5 件は行ごと捨てる");
        ok(Sug.parse(pick(A, 1, "a", "b", "c", "d", "a")) == null, "重なりを数える前に 5 件超は捨てる");
        ok(Sug.parse(pick(A, 1, "あ".repeat(41))) == null, "41 字は行ごと捨てる");
        ok(Sug.parse(pick(A, 1, "ok", "あ".repeat(41))) == null, "1 件でも 41 字なら行ごと捨てる");
        ok(Sug.parse(pick(A, 1, "😀".repeat(41))) == null, "絵文字 41 字");
        // 中身の形
        ok(Sug.parse("cli sug " + A + " 1 pick " + b64("はい") + "=") == null, "詰め物（=）は受けない");
        ok(Sug.parse("cli sug " + A + " 1 pick ab+d") == null, "標準の base64（+）は受けない");
        ok(Sug.parse("cli sug " + A + " 1 pick ab/d") == null, "標準の base64（/）は受けない");
        ok(Sug.parse("cli sug " + A + " 1 pick あ") == null, "base64url でない字");
        ok(Sug.parse("cli sug " + A + " 1 pick " + Base64.getUrlEncoder().withoutPadding().encodeToString(new byte[]{(byte) 0xFF, (byte) 0xFE})) == null, "UTF-8 でない");
        ok(Sug.parse("cli sug " + A + " 1 pick " + Base64.getUrlEncoder().withoutPadding().encodeToString(new byte[0])) == null, "空の字");
        ok(Sug.parse(pick(A, 1, "   ")) == null, "空白だけ");
        ok(Sug.parse(pick(A, 1, "a\nb")) == null, "改行");
        ok(Sug.parse(pick(A, 1, "a\tb")) == null, "タブ");
        ok(Sug.parse(pick(A, 1, "a\u0007b")) == null, "制御の字");
        ok(Sug.parse(pick(A, 1, "a\u2028b")) == null, "行区切り");
        // 1 行の長さ
        StringBuilder big = new StringBuilder("cli sug " + A + " 1 pick ");
        while (big.length() <= Sug.MAX_LINE) big.append('A');
        ok(Sug.parse(big.toString()) == null, "1 行 " + Sug.MAX_LINE + " 字超");
    }

    static void store() {
        Sug.Store s = new Sug.Store();
        eq(0, s.items(A).size(), "始めは空");
        ok(s.apply(Sug.parse(pick(A, 5, "はい", "いいえ"))), "入れた＝変わった");
        eq(Arrays.asList("はい", "いいえ"), s.items(A), "中身");
        eq(0, s.items(B).size(), "別の会話は空");
        ok(!s.apply(Sug.parse(pick(A, 5, "はい", "いいえ"))), "同じ行は変わらない");
        ok(!s.apply(Sug.parse(pick(A, 4, "古い"))), "古い通しは受けない");
        eq(Arrays.asList("はい", "いいえ"), s.items(A), "古い行で替えない");
        ok(s.apply(Sug.parse(pick(A, 5, "はい"))), "同じ通しの言い直しは受ける");
        ok(s.apply(Sug.parse(pick(A, 6, "次"))), "新しい通しで替わる");
        eq(Arrays.asList("次"), s.items(A), "替わった");
        ok(!s.apply(null), "null");
        // サーバーの「消す」
        ok(s.apply(Sug.parse("cli sug " + A + " 6 - -")), "消す＝変わった");
        eq(0, s.items(A).size(), "消えた");
        ok(!s.apply(Sug.parse("cli sug " + A + " 6 - -")), "もう無い物を消しても変わらない");
        // サーバーの「消す」は番の床にしない（同じ通しで、その番の終わりに候補が来る）
        ok(s.apply(Sug.parse(pick(A, 6, "終わりの候補"))), "消した後の同じ通しの候補は受ける");
        // サーバーの「消す」は通しに関わらず効く（番の始め直しで通しが 1 から振り直される）
        ok(s.apply(Sug.parse("cli sug " + A + " 2 - -")), "小さい通しの「消す」も効く");
        eq(0, s.items(A).size(), "消えた");
        ok(s.apply(Sug.parse(pick(A, 6, "終わりの候補"))), "戻す");
        // スマホが消した（送信・新しいユーザーの塊）: この番以下の遅れた行は受けない
        ok(s.dismiss(A), "消した＝変わった");
        eq(0, s.items(A).size(), "消えた");
        ok(!s.dismiss(A), "もう無い");
        ok(!s.apply(Sug.parse(pick(A, 6, "遅れて来た古い行"))), "消した番と同じ通しの遅れた行は受けない");
        ok(!s.apply(Sug.parse(pick(A, 3, "もっと古い"))), "古い通しも受けない");
        ok(s.apply(Sug.parse(pick(A, 7, "次の番"))), "次の番の候補は受ける");
        eq(Arrays.asList("次の番"), s.items(A), "次の番");
        ok(!s.dismiss(null) && !s.dismiss(B), "無い会話・null");
        // 番の始め直し: スマホが消して床がある状態でも、サーバーの「消す」・始め直しで床を下ろし、振り直された小さい通しを受ける
        ok(!s.apply(Sug.parse(pick(A, 3, "床の下"))), "（床 6 の下の通しは受けない）");
        ok(s.apply(Sug.parse("cli sug " + A + " 1 - -")), "受け口の「消す」は小さい通しでも効く（今ある候補が消える）・床も下ろす");
        ok(s.apply(Sug.parse(pick(A, 1, "振り直し後の候補"))), "床を下ろした後は小さい通しも受ける");
        ok(s.dismiss(A), "電話が消す（床は 1）");
        ok(!s.apply(Sug.parse(pick(A, 1, "遅れた行"))), "床の通しは受けない");
        ok(!s.restart(A) && !s.restart(null), "始め直し（候補は無い・変わらない）");
        ok(s.apply(Sug.parse(pick(A, 1, "始め直し後"))), "始め直しで床を下ろす＝小さい通しを受ける");
        ok(s.restart(A), "始め直し＝その会話の候補を忘れる");
        eq(0, s.items(A).size(), "消えた");
        ok(!s.userSeen(A, 50), "（見た発言の番を 50 にする）");
        ok(s.apply(Sug.parse(pick(A, 1, "x"))), "候補");
        s.restart(A);
        ok(!s.userSeen(A, 2), "始め直しで見た発言の番も忘れる＝小さい番でも最初は覚えるだけ");
        ok(s.apply(Sug.parse(pick(A, 1, "y"))), "候補");
        ok(s.userSeen(A, 3), "振り直された番で新しい発言を見分けられる");
        s.restart(A);
        ok(s.apply(Sug.parse(pick(A, 7, "次の番"))), "（この先の試験のため元へ戻す）");
        // 新しいユーザーの塊
        ok(!s.userSeen(A, 10), "最初に見た時は覚えるだけ（今ある候補を消さない）");
        eq(1, s.items(A).size(), "候補はそのまま");
        ok(!s.userSeen(A, 10), "同じ番は何もしない");
        ok(!s.userSeen(A, 4), "小さくなっても（流れの送り直し）消さない");
        ok(!s.userSeen(A, 10), "覚えは下げない（また 10 を見ても新しくない）");
        ok(s.userSeen(A, 11), "新しい発言＝消す");
        eq(0, s.items(A).size(), "消えた");
        ok(!s.userSeen(A, 12), "消す候補が無ければ変わらない（覚えは進む）");
        ok(!s.userSeen(null, 1), "null");
        ok(s.apply(Sug.parse(pick(A, 20, "また"))), "次の番の候補");
        ok(!s.userSeen(A, 12), "覚えより大きくなければ何もしない");
        eq(1, s.items(A).size(), "残る");
        // 会話の切り替え・つなぎ直し
        s.clear();
        eq(0, s.size(), "全部忘れた");
        ok(s.apply(Sug.parse(pick(A, 1, "戻った後の候補"))), "忘れた後は床も無い（同じ通しも受ける）");
        ok(!s.userSeen(A, 5), "忘れた後の最初の発言は覚えるだけ");
        // 会話ごとに別
        ok(s.apply(Sug.parse(pick(B, 1, "B の候補"))), "別の会話");
        ok(s.dismiss(A) && s.items(B).size() == 1, "A を消しても B は残る");
        // 持つ数の上限（古い方から捨てる）
        Sug.Store t = new Sug.Store();
        for (int i = 1; i <= 40; i++) t.apply(Sug.parse(pick(lid(100 + i), 1, "x")));
        eq(16, t.size(), "覚える会話は 16 まで");
        eq(0, t.items(lid(101)).size(), "古い会話から捨てる");
        eq(1, t.items(lid(140)).size(), "新しい会話は残る");
        // 流れの中の一番新しいユーザーの発言の番
        eq(0L, Sug.lastUserSeq(null), "null");
        eq(0L, Sug.lastUserSeq(new ArrayList<Conv.Block>()), "空");
        List<Conv.Block> bl = new ArrayList<>();
        bl.add(Conv.block("cb 1 3 u 1000 " + b64("やって")));
        bl.add(Conv.block("cb 1 4 a 1000 " + b64("A にしますか")));
        bl.add(Conv.block("cb 1 6 u 1000 " + b64("はい")));
        bl.add(Conv.block("cb 1 7 a 1000 " + b64("了解")));
        eq(6L, Sug.lastUserSeq(bl), "一番新しい発言（user）の番");
        List<Conv.Block> al = new ArrayList<>();
        al.add(Conv.block("cb 1 4 a 1000 " + b64("返事だけ")));
        eq(0L, Sug.lastUserSeq(al), "発言が無ければ 0");
    }

    static void armedShown() {
        Can.forget();
        // サーバーが sug を言わない（caps）・can が sug を言わない・can が来ていない会話には出さない
        Can.learnLine("can " + A + " send,sug");
        Can.learnLine("can " + B + " send");
        ok(Sug.allowed(A), "can が sug を言う会話");
        ok(!Sug.allowed(B), "can が sug を言わない会話");
        ok(!Sug.allowed(lid(9)), "can が来ていない会話は「言っていない」＝出さない");
        ok(!Sug.allowed(null), "null");
        ok(Sug.armed(true, true, true, A), "全部そろえば使える");
        ok(!Sug.armed(false, true, true, A), "受け口が sug を言わない（caps）");
        ok(!Sug.armed(true, false, true, A), "新しい会話の画面・一覧では使わない");
        ok(!Sug.armed(true, true, false, A), "欄が開いていない");
        ok(!Sug.armed(true, true, true, B), "can が sug を言わない会話");
        ok(!Sug.armed(true, true, true, lid(9)), "can が来ていない会話");
        ok(!Sug.armed(true, true, true, null), "会話が無い");
        // 帯を今見せるか
        ok(Sug.shown(true, 2, true, false, true, false), "候補があり・欄が空・変換中でない");
        ok(!Sug.shown(false, 2, true, false, true, false), "armed でない");
        ok(!Sug.shown(true, 0, true, false, true, false), "候補が無い");
        ok(!Sug.shown(true, 2, false, false, true, false), "欄に字がある");
        ok(!Sug.shown(true, 2, true, true, true, false), "変換中（未確定の字を空と見ない）");
        ok(!Sug.shown(true, 2, true, false, false, false), "書き換えられない欄");
        ok(!Sug.shown(true, 2, true, false, true, true), "低い板（キーボードが出た横画面）では出さない");
        // 全部の組み合わせで、見せるのは「全部そろった」時だけ
        int shown = 0;
        for (int m = 0; m < 64; m++) {
            boolean r = Sug.shown((m & 1) != 0, (m & 2) != 0 ? 2 : 0, (m & 4) != 0, (m & 8) != 0, (m & 16) != 0, (m & 32) != 0);
            boolean want = (m & 1) != 0 && (m & 2) != 0 && (m & 4) != 0 && (m & 8) == 0 && (m & 16) != 0 && (m & 32) == 0;
            eq(want, r, "組み合わせ " + m);
            if (r) shown++;
        }
        eq(1, shown, "見せる組み合わせは 1 つだけ");
        Can.forget();
    }

    static void speak() {
        eq("候補: はい", Sug.speak("はい"), "読み上げは「候補: ○○」");
        eq("候補: はい", Sug.speak("はい", false), "台本の選び肢");
        eq("AI の候補: テストを回して", Sug.speak("テストを回して", true), "AI の候補は「AI の候補: ○○」");
    }

    /** 元が ai の行（1 件・同じ形の検査）と、pick との見分け。 */
    static void aiLines() {
        Sug.Got g = Sug.parse(ai(A, 7, "テストを回して"));
        ok(g != null, "ai の行");
        ok(g.ai, "元は ai");
        eq(Arrays.asList("テストを回して"), g.items, "中身");
        eq(7L, g.seq, "通し");
        ok(!Sug.parse(pick(A, 7, "はい")).ai, "pick は ai でない");
        ok(!Sug.parse("cli sug " + A + " 7 - -").ai, "消す行は ai でない");
        ok(Sug.parse(ai(A, 1, "あ".repeat(41))) == null, "ai も 41 字は行ごと捨てる");
        ok(Sug.parse(ai(A, 1, "a\nb")) == null, "ai も改行は捨てる");
        ok(Sug.parse("cli sug " + A + " 1 ai -") == null, "ai の中身が「-」");
        ok(Sug.parse(ai(A, 1, "a", "b", "c", "d", "e")) == null, "ai も 5 件は捨てる");
    }

    /** 持ち方（元を覚える・同じ通しで台本から AI へ替わる・消す）。 */
    static void aiStore() {
        Sug.Store s = new Sug.Store();
        ok(!s.ai(A) && !s.ai(null), "始めは AI でない");
        ok(s.apply(Sug.parse(ai(A, 5, "続けて"))), "AI の候補を入れた");
        ok(s.ai(A), "元は AI");
        ok(!s.ai(B), "別の会話は AI でない");
        ok(!s.apply(Sug.parse(ai(A, 5, "続けて"))), "同じ行は変わらない");
        ok(s.apply(Sug.parse(pick(A, 5, "続けて"))), "同じ字でも元が替われば見た目が変わる＝変わった");
        ok(!s.ai(A), "台本に替わった");
        ok(s.apply(Sug.parse(ai(A, 6, "次"))), "新しい通しの AI の候補");
        ok(s.ai(A), "AI");
        ok(s.apply(Sug.parse("cli sug " + A + " 6 - -")), "消す");
        ok(!s.ai(A), "消えれば AI でもない");
        ok(s.apply(Sug.parse(ai(A, 6, "もう一度"))), "消した後の同じ通しは受ける");
        ok(s.dismiss(A), "電話が消した");
        ok(!s.ai(A), "消えた");
        ok(!s.apply(Sug.parse(ai(A, 6, "遅れた AI"))), "消した番以下の遅れた AI の候補は受けない");
        ok(s.apply(Sug.parse(ai(A, 7, "次の番"))), "次の番は受ける");
        ok(s.restart(A), "始め直しで忘れる");
        ok(!s.ai(A), "忘れた");
    }

    static void viewDue() {
        eq(1, Sug.viewWant(true, true), "見えていて板が開いている");
        eq(0, Sug.viewWant(true, false), "会話を閉じた");
        eq(0, Sug.viewWant(false, true), "裏・画面オフ");
        eq(0, Sug.viewWant(false, false), "どちらも無い");
        eq("sugv 1", Sug.viewLine(true), "見えている");
        eq("sugv 0", Sug.viewLine(false), "見えない");
        // 言うのは、接続ごとの最初の 1 回（0 も）と、値が替わった時だけ
        ok(Sug.viewDue(true, -1, -1, -1, 1, 5, 1), "まだ言っていない（1）");
        ok(Sug.viewDue(true, -1, -1, -1, 1, 5, 0), "まだ言っていない（0 も 1 回言う）");
        ok(!Sug.viewDue(true, 1, 5, 1, 1, 5, 1), "同じ接続・同じ値は言い直さない");
        ok(Sug.viewDue(true, 1, 5, 1, 1, 5, 0), "値が替わった＝言う");
        ok(Sug.viewDue(true, 1, 5, 0, 1, 5, 1), "戻った＝言う");
        ok(Sug.viewDue(true, 1, 5, 1, 1, 6, 1), "接続が替わった＝言い直す（受け口は接続ごとに覚える）");
        ok(Sug.viewDue(true, 1, 5, 1, 2, 5, 1), "道が替わった＝言い直す");
        ok(!Sug.viewDue(false, -1, -1, -1, 1, 5, 1), "caps に sug が無い受け口へは言わない");
        ok(!Sug.viewDue(false, 1, 5, 0, 1, 5, 1), "言わない受け口は値が替わっても言わない");
    }

    static class Tcp extends ObjsTest.Tcp {
        boolean sug, sugWhy;

        public boolean sug() {
            return sug;
        }

        public boolean sugWhy() {
            return sugWhy;
        }
    }

    static Out out(Tcp wifi) {
        Out o = new Out(new Tcp(), wifi, new ObjsTest.NullBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        return o;
    }

    /** caps に sug が無いサーバーへは sugv を送らない（古いサーバーは知らない行を形の外として接続ごと切る）。 */
    static void gate() {
        Tcp wifi = new Tcp();
        Out o = out(wifi);
        ok(!o.canSug(), "sug が無ければ偽");
        eq(Out.Res.DOWN, o.conv("sugv 1"), "sug を言わない受け口へは送らない（1）");
        eq(Out.Res.DOWN, o.conv("sugv 0"), "sug を言わない受け口へは送らない（0）");
        eq(0, wifi.sent.size(), "何も出ていない");
        eq(Out.Res.OK, o.conv(Conv.csayLine(A, "渡す", false)), "csay は今のまま通る");
        wifi.sug = true;
        ok(o.canSug(), "sug があれば真");
        eq(Out.Res.OK, o.conv("sugv 1"), "sug の受け口へは送る（1）");
        eq(Out.Res.OK, o.conv("sugv 0"), "sug の受け口へは送る（0）");
        ok(wifi.sent.contains("sugv 1") && wifi.sent.contains("sugv 0"), "行がそのまま届く");
        for (String bad : new String[]{"sugv", "sugv 2", "sugv -1", "sugv 1 x", "sugv  1", "SUGV 1", "sugv yes"}) {
            eq(Out.Res.DOWN, o.conv(bad), "形の外は送らない [" + bad + "]");
        }
        wifi.convSay = false;
        ok(!o.canSug(), "convsay が無ければ偽");
        eq(Out.Res.DOWN, o.conv("sugv 1"), "convsay が無ければ送らない");
        wifi.convSay = true;
        wifi.conv = false;
        ok(!o.canSug(), "conv が無ければ偽");
        eq(Out.Res.DOWN, o.conv("sugv 1"), "conv が無ければ送らない");
        wifi.conv = true;
    }

    static final String[] WHY_WORDS = {"agy", "out", "noplan", "nocli", "login", "old", "unsafe", "shell", "paused", "retry", "quota", "cver", "nostop", "dead", "missed"};

    /** 「cli sgw <lid> <通し> <語|->」の読み（形の外は null）。 */
    static void whyParse() {
        Sug.WhyGot g = Sug.parseWhy("cli sgw " + A + " 5 agy");
        ok(g != null && g.lid.equals(A) && "agy".equals(g.word), "語の行");
        g = Sug.parseWhy("cli sgw " + A + " 5 -");
        ok(g != null && g.lid.equals(A) && g.word == null, "消す行");
        for (String w : WHY_WORDS) ok(Sug.parseWhy("cli sgw " + A + " 5 " + w) != null, "約束の語 " + w);
        for (String bad : new String[]{"cli sgw", "cli sgw " + A, "cli sgw " + A + " 5 ", "cli sgw " + A + " 5 agy x", "cli sgw  " + A + " agy",
                "cli sgw local_x 5 agy", "cli sgw " + A + " agy", "cli sgw " + A + " x agy", "cli sgw " + A + " 1234567890 agy", "cli sgw " + A + " -1 agy", "cli sgw " + A + " 5 AGY", "cli sgw " + A + " 5 ag-y", "cli sgw " + A + " 5 a1", "cli sgw " + A + " 5 abcdefghijklmnopq",
                "cli sug " + A + " agy", "cli sgx " + A + " agy", "cli  sgw " + A + " agy", "sgw " + A + " agy"}) {
            ok(Sug.parseWhy(bad) == null, "形の外は捨てる [" + bad + "]");
        }
        ok(Sug.parseWhy(null) == null, "null");
        StringBuilder big = new StringBuilder("cli sgw " + A + " 5 ");
        while (big.length() <= Sug.MAX_LINE) big.append('a');
        ok(Sug.parseWhy(big.toString()) == null, "長すぎる行は捨てる");
        ok(Sug.parse("cli sgw " + A + " 5 agy") == null, "cli sug の読み手は sgw の行を読まない");
    }

    /** 語 → 画面の文。約束の語は全部に文がある・知らない語は null（出さない）・造語を出さない。 */
    static void whyText() {
        for (String w : WHY_WORDS) {
            String t = Sug.whyText(w);
            ok(t != null && !t.isEmpty() && t.length() <= 60, "文がある・短い " + w + " [" + t + "]");
            eq(Sug.WHY_HEAD() + "：" + t, Sug.whyFull(w), "詳しい文 " + w);
        }
        ok(Sug.whyText("zzz") == null && Sug.whyFull("zzz") == null && Sug.whyText(null) == null && Sug.whyFull(null) == null, "知らない語・null は文が無い");
        eq("この会話では AI の候補は出ません", Sug.WHY_HEAD(), "頭の文");
        eq("Antigravity の利用の許可がありません（設定で有効にできます）", Sug.whyText("agy"), "Antigravity の許可");
        ok(Sug.whyText("off") == null && Sug.whyText("own") == null, "自分で選んだ設定（off・own）は受け口が訳にしない＝文も無い");
        eq("ログインが切れています", Sug.whyText("login"), "ログイン切れ");
        eq("使用回数の上限に達しました（1 時間後に再開）", Sug.whyText("quota"), "枠");
        eq("この AI はツールを止める設定が確かめられないため、対象外です", Sug.whyText("noplan"), "止める型が確かめられない");
        for (String w : WHY_WORDS) {
            String t = Sug.whyText(w);
            for (String bad : new String[]{"気づき", "札", "受け口", "見張り", "釦", "板"}) ok(!t.contains(bad), "造語を出さない " + w + " [" + bad + "]");
        }
    }

    /** 持ち方（会話ごと・同じ語は変わらない・消す・送信と新しい発言と始め直しと切り替えで消す・数の上限）。 */
    static void whyStore() {
        Sug.Store s = new Sug.Store();
        ok(s.why(A) == null && s.why(null) == null, "始めは無い");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 agy")), "入れた＝変わった");
        eq("agy", s.why(A), "覚えた");
        ok(s.why(B) == null, "別の会話には無い");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 agy")), "同じ語は変わらない");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 login")), "語が替わった");
        eq("login", s.why(A), "替わった");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 -")), "消す＝変わった");
        ok(s.why(A) == null && !s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 -")), "消した後の消すは変わらない");
        ok(!s.applyWhy(null), "null は何もしない");
        // 訳は候補の行（apply）とは別の持ち方＝互いに消さない
        s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 login"));
        ok(s.apply(Sug.parse(pick(A, 3, "はい"))), "候補を入れる");
        eq("login", s.why(A), "候補を入れても訳は残る（出し分けは画面の側＝候補が先）");
        ok(s.apply(Sug.parse("cli sug " + A + " 3 - -")), "候補を消す");
        eq("login", s.why(A), "候補を消しても訳は残る");
        // 送信・新しいユーザーの塊・始め直し・切り替え
        ok(s.dismiss(A), "送った＝訳が消えて変わった");
        ok(s.why(A) == null, "訳も消えた");
        ok(!s.dismiss(A), "もう何も無い");
        s.applyWhy(Sug.parseWhy("cli sgw " + A + " 6 quota"));
        eq(0L, (long) s.items(A).size(), "候補は無い");
        ok(s.userSeen(A, 1) == false, "最初に見た番は覚えるだけ");
        ok(s.userSeen(A, 2), "新しいユーザーの塊＝訳も消える（変わった）");
        ok(s.why(A) == null, "消えた");
        s.applyWhy(Sug.parseWhy("cli sgw " + A + " 7 quota"));
        ok(s.restart(A), "番の始め直しで忘れる（変わった）");
        ok(s.why(A) == null, "忘れた");
        s.applyWhy(Sug.parseWhy("cli sgw " + A + " 5 dead"));
        s.applyWhy(Sug.parseWhy("cli sgw " + B + " 5 dead"));
        s.clear();
        ok(s.why(A) == null && s.why(B) == null, "切り替え・つなぎ直しで全部忘れる");
        // 数の上限（候補と同じ 16 会話まで・古い方から捨てる）
        for (int i = 1; i <= 19; i++) s.applyWhy(Sug.parseWhy("cli sgw " + lid(100 + i) + " 5 login"));
        ok(s.why(lid(101)) == null && s.why(lid(119)) != null, "古い方から捨てる（16 会話まで）");
    }

    /** 送った後に遅れて届いた古い訳は戻らない（通しの床・候補と同じ）。サーバーの「-」で床が下りる。 */
    static void whyFloor() {
        Sug.Store s = new Sug.Store();
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 7 agy")), "訳が出た（通し 7）");
        eq("agy", s.why(A), "出ている");
        ok(s.dismiss(A), "送った＝訳が消えた");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 7 agy")), "送った後に遅れて届いた同じ通しの訳は戻らない");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 6 login")), "もっと古い通しも戻らない");
        ok(s.why(A) == null, "出ていない");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 9 login")), "次の返事（通し 9）の訳は受ける");
        eq("login", s.why(A), "出た");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 8 old")), "今の訳より古い通しは受けない");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 9 login")), "同じ通し・同じ語は変わらない");
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 10 login")), "通しだけ新しくなっても見える物は変わらない");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 11 old")), "語が替われば替わる");
        // サーバーの「-」は通しに関わらず効き、床も下ろす（番の始め直しで通しが 1 から振り直される）
        s.dismiss(A);
        ok(!s.applyWhy(Sug.parseWhy("cli sgw " + A + " 11 -")), "消した後の消すは変わらない（でも床は下りる）");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 1 quota")), "床が下りたので小さい通しの訳も受ける");
        // 始め直し・切り替えでも床を忘れる
        s.dismiss(A);
        ok(!s.restart(A), "始め直し（何も出ていない）");
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 1 quota")), "始め直しで床を忘れた");
        s.dismiss(A);
        s.clear();
        ok(s.applyWhy(Sug.parseWhy("cli sgw " + A + " 1 quota")), "全部忘れた");
        // 新しいユーザーの塊でも同じ床
        Sug.Store u = new Sug.Store();
        u.applyWhy(Sug.parseWhy("cli sgw " + A + " 4 agy"));
        ok(!u.userSeen(A, 1), "最初に見た番は覚えるだけ");
        ok(u.userSeen(A, 5), "新しい発言＝消える");
        ok(!u.applyWhy(Sug.parseWhy("cli sgw " + A + " 4 agy")), "遅れた古い訳は戻らない");
        eq("失敗したため、この会話では止めています", Sug.whyText("dead"), "dead の文");
    }

    /** 帯を出すか（候補が無くても訳があれば出す・ほかの条件は候補と同じ）。 */
    static void whyShown() {
        ok(Sug.shown(true, 0, true, true, false, true, false), "候補が無く訳がある＝出す");
        ok(!Sug.shown(true, 0, false, true, false, true, false), "候補も訳も無い＝出さない");
        ok(Sug.shown(true, 2, false, true, false, true, false), "候補だけ＝出す（今まで通り）");
        ok(Sug.shown(true, 2, true, true, false, true, false), "候補も訳も＝出す（帯の中身は候補が先）");
        ok(!Sug.shown(false, 0, true, true, false, true, false), "armed でなければ出さない");
        ok(!Sug.shown(true, 0, true, false, false, true, false), "欄に字がある間は畳む");
        ok(!Sug.shown(true, 0, true, true, true, true, false), "変換中は出さない");
        ok(!Sug.shown(true, 0, true, true, false, false, false), "書き換えられない欄には出さない");
        ok(!Sug.shown(true, 0, true, true, false, true, true), "低い板には出さない");
    }

    /** sugv の値（見えていてサーバーが sugw を言う時だけ 2）。 */
    static void whyView() {
        eq(2, Sug.viewWant(true, true, true), "見えていて sugw がある");
        eq(1, Sug.viewWant(true, true, false), "sugw が無い受け口へは 1 のまま");
        eq(0, Sug.viewWant(true, false, true), "会話を閉じた");
        eq(0, Sug.viewWant(false, true, true), "裏・画面オフ");
        eq(0, Sug.viewWant(false, false, true), "どちらも無い");
        eq("sugv 2", Sug.viewLine(2), "訳も読める");
        eq("sugv 1", Sug.viewLine(1), "見えている");
        eq("sugv 0", Sug.viewLine(0), "見えない");
        eq("sugv 0", Sug.viewLine(7), "知らない値は見えない");
        eq("sugw", Sug.CAP_WHY, "caps の語");
        // 1 → 2（サーバーが後から sugw を言った・つなぎ直し）も、値が替わった時に言う
        ok(Sug.viewDue(true, 1, 5, 1, 1, 5, 2), "1 から 2 に替わった＝言う");
        ok(Sug.viewDue(true, 1, 5, 2, 1, 5, 1), "2 から 1 に替わった＝言う");
        ok(!Sug.viewDue(true, 1, 5, 2, 1, 5, 2), "同じ 2 は言い直さない");
    }

    /** sugw を言わないサーバーへは「sugv 2」を送らない（古いサーバーは知らない値を形の外として接続ごと切る）・sug も無ければ 1・0 も送らない。 */
    static void whyGate() {
        Tcp wifi = new Tcp();
        Out o = out(wifi);
        wifi.sug = true;
        ok(o.canSug() && !o.canSugWhy(), "sug だけ（sugw が無い）");
        eq(Out.Res.DOWN, o.conv("sugv 2"), "sugw を言わない受け口へ 2 は送らない");
        eq(Out.Res.OK, o.conv("sugv 1"), "1 は今まで通り");
        wifi.sugWhy = true;
        ok(o.canSugWhy(), "sugw があれば真");
        eq(Out.Res.OK, o.conv("sugv 2"), "sugw の受け口へは 2 を送る");
        ok(wifi.sent.contains("sugv 2"), "行がそのまま届く");
        eq(Out.Res.OK, o.conv("sugv 0"), "0 も送る");
        wifi.sug = false;
        ok(!o.canSugWhy(), "sug が無ければ sugw も偽");
        eq(Out.Res.DOWN, o.conv("sugv 2"), "sug が無ければ送らない");
        wifi.sug = true;
        wifi.convSay = false;
        ok(!o.canSugWhy(), "convsay が無ければ偽");
        eq(Out.Res.DOWN, o.conv("sugv 2"), "convsay が無ければ送らない");
        wifi.convSay = true;
        wifi.conv = false;
        ok(!o.canSugWhy(), "conv が無ければ偽");
        wifi.conv = true;
        for (String bad : new String[]{"sugv 3", "sugv 22", "sugv 2 x", "sugv  2"}) eq(Out.Res.DOWN, o.conv(bad), "形の外は送らない [" + bad + "]");
    }

    static class Clis implements Link.Listener {
        final List<String> got = new ArrayList<>();

        public void state(Link.State s) {
        }

        public void released() {
        }

        public synchronized void cli(String body) {
            got.add(body);
        }

        synchronized String text() {
            return got.toString();
        }

        synchronized int size() {
            return got.size();
        }
    }

    static void waitGot(Clis c, int want) throws InterruptedException {
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            if (c.size() >= want) return;
            Thread.sleep(10);
        }
    }

    /** Link: caps の sug（conv・convsay が前提）・cli sug は caps に sug の接続だけ受ける（clilive が無くても）・署名の合わない行は切る・ほかの cli は clilive のまま。 */
    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 41);
        final String nonce = "1112131415161718191a1b1c1d1e1f20";
        final Clis c = new Clis();
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        // 1) sug を言うサーバー（clilive は無い＝Claude のアプリの会話だけのサーバーでも届く）
        Link l1 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        NewCoreTest.upPipe(l1, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug");
        ok(l1.sugOk(), "caps の sug（conv・convsay と一緒）");
        String line = pick(A, 3, "はい", "いいえ");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(NewCoreTest.signedLine(key, nonce, line));
        w.write(NewCoreTest.signedLine(key, nonce, "cli sug " + A + " 4 - -"));
        cur[0].feed(w.toByteArray());
        waitGot(c, 2);
        eq(Arrays.asList(line, "cli sug " + A + " 4 - -").toString(), c.text(), "署名を外して渡す");
        // 読む所は Sug.parse（形の外はここで捨てられる）
        ok(Sug.parse(c.got.get(0)) != null && Sug.parse(c.got.get(1)).items.isEmpty(), "渡った行を読める");
        // ほかの cli の行は clilive が無ければ今まで通り使わない
        c.got.clear();
        cur[0].feed(NewCoreTest.signedLine(key, nonce, "cli draft " + A + " " + b64("書きかけ")));
        Thread.sleep(200);
        eq("[]", c.text(), "clilive が無ければほかの cli の行は使わない（今のまま）");
        l1.stop();
        // 2) 古いサーバー（sug を言わない）: clilive があっても cli sug は使わない・ほかの cli は今まで通り
        c.got.clear();
        Link l2 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l2, cur, fromPhone, key, nonce, "caps wheelf conv convsay clilive");
        ok(!l2.sugOk(), "caps に無い（古い受け口）は false");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, line));
        Thread.sleep(200);
        eq("[]", c.text(), "sug を言わない接続の cli sug は使わない");
        String draft = "cli draft " + A + " " + b64("書きかけ");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, draft));
        waitGot(c, 1);
        eq(Arrays.asList(draft).toString(), c.text(), "clilive の接続のほかの cli の行は今まで通り");
        l2.stop();
        // 3) conv・convsay が無ければ偽（sug だけでは使わない）
        c.got.clear();
        Link l3 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l3, cur, fromPhone, key, nonce, "caps wheelf sug");
        ok(!l3.sugOk(), "conv が無ければ偽");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, line));
        Thread.sleep(200);
        eq("[]", c.text(), "conv が無い接続の cli sug は使わない");
        l3.stop();
        Link l3b = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l3b, cur, fromPhone, key, nonce, "caps wheelf conv sug");
        ok(!l3b.sugOk(), "convsay が無ければ偽");
        l3b.stop();
        // 4) 署名の合わない cli sug は切る（BADKEY）
        c.got.clear();
        Link l4 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l4, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug");
        cur[0].feed((line + " 0000000000000000000000000000000000000000000000000000000000000000\n").getBytes(StandardCharsets.UTF_8));
        NewCoreTest.waitFor(l4, Link.State.BADKEY, "署名の合わない cli sug は切る");
        eq("[]", c.text(), "合わない行は渡さない");
        l4.stop();
        // 5) 形の外の行は署名が合っていても Sug.parse が捨てる（渡るが読めない）
        c.got.clear();
        Link l5 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l5, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug");
        String broken = "cli sug " + A + " 1 pick " + b64("x") + "," + b64("y") + "," + b64("z") + "," + b64("w") + "," + b64("v");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, broken));
        waitGot(c, 1);
        ok(Sug.parse(c.got.get(0)) == null, "5 件の行は読めない（捨てる）");
        l5.stop();
        Can.forget();
    }

    /** Link の caps の sugw（sug と一緒の時だけ）・cli sgw は caps に sugw の接続だけ受ける・署名違いは切る・sug だけの接続では cli sug は受けて cli sgw は捨てる。 */
    static void whyLink() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 41);
        final String nonce = "1112131415161718191a1b1c1d1e1f20";
        final Clis c = new Clis();
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        String why = "cli sgw " + A + " 5 agy";
        // 1) sug と sugw を言うサーバー
        Link l1 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        NewCoreTest.upPipe(l1, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug sugw");
        ok(l1.sugOk() && l1.sugWhyOk(), "caps の sug と sugw");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(NewCoreTest.signedLine(key, nonce, why));
        w.write(NewCoreTest.signedLine(key, nonce, "cli sgw " + A + " 5 -"));
        cur[0].feed(w.toByteArray());
        waitGot(c, 2);
        eq(Arrays.asList(why, "cli sgw " + A + " 5 -").toString(), c.text(), "署名を外して渡す");
        ok(Sug.parseWhy(c.got.get(0)) != null && Sug.parseWhy(c.got.get(1)).word == null, "渡った行を読める");
        l1.stop();
        // 2) sug だけ（sugw が無い古いサーバー）: cli sug は受けて cli sgw は使わない
        c.got.clear();
        Link l2 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l2, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug");
        ok(l2.sugOk() && !l2.sugWhyOk(), "sugw が無ければ偽");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, why));
        Thread.sleep(200);
        eq("[]", c.text(), "sugw を言わない接続の cli sgw は使わない");
        String line = pick(A, 3, "はい");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, line));
        waitGot(c, 1);
        eq(Arrays.asList(line).toString(), c.text(), "cli sug は今まで通り");
        l2.stop();
        // 3) sugw だけ（sug が無い）・conv が無い: 偽
        Link l3 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l3, cur, fromPhone, key, nonce, "caps wheelf conv convsay sugw");
        ok(!l3.sugWhyOk(), "sug が無ければ sugw も偽");
        l3.stop();
        Link l3b = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l3b, cur, fromPhone, key, nonce, "caps wheelf sug sugw");
        ok(!l3b.sugWhyOk(), "conv が無ければ偽");
        l3b.stop();
        // 4) 署名の合わない cli sgw は切る
        c.got.clear();
        Link l4 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l4, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug sugw");
        cur[0].feed((why + " 0000000000000000000000000000000000000000000000000000000000000000\n").getBytes(StandardCharsets.UTF_8));
        NewCoreTest.waitFor(l4, Link.State.BADKEY, "署名の合わない cli sgw は切る");
        eq("[]", c.text(), "合わない行は渡さない");
        l4.stop();
        // 5) 形の外の行は署名が合っていても Sug.parseWhy が捨てる
        c.got.clear();
        Link l5 = NewCoreTest.pipeLink(key, cur, fromPhone, c);
        fromPhone.clear();
        NewCoreTest.upPipe(l5, cur, fromPhone, key, nonce, "caps wheelf conv convsay sug sugw");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, "cli sgw " + A + " 5 BAD"));
        waitGot(c, 1);
        ok(Sug.parseWhy(c.got.get(0)) == null, "形の外は読めない（捨てる）");
        l5.stop();
        Can.forget();
    }
}
