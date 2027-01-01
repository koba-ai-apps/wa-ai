import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Caps;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.NewConvLogic;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Side;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.style.Tokens;

/**
 * AI の種類ごとの「できる事の表」（サーバーの caps clicap・「clicap 1」・「cap <種類> <鍵>=<値> …」）。
 * 読み手の文法・上限・知らない鍵を捨てる事・型違い・login／usg・perm／pk／ask／pd_*_t・表あり／なしで見た目（名前・担当・色）が同じ事・
 * 下のバーの使用量の群の引き・権限の説明の表先／LEGACY・表の色のコントラスト・clicap を言わないサーバーへ言わない事・
 * Link の受け渡し（caps に clicap の接続だけ・署名の合わない行は切る）・RemoteService の言う順と表を忘れる時機（ソースの読み）。javac と java だけ。
 * 引数 1＝リポジトリの根（RemoteService.java を読む）。
 */
public class CapTest {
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

    public static void main(String[] a) throws Exception {
        parse();
        limits();
        typed();
        known();
        store();
        same();
        usage();
        permNote();
        step5(a.length > 0 ? a[0] : "..");
        contrast();
        gate();
        link();
        order(a.length > 0 ? a[0] : "..");
        System.out.println("CapTest ok（" + n + "）");
    }

    static void parse() {
        Caps.Row r = Caps.parse("cap ccli login=claude usg=claude");
        eq("ccli", r.kind, "種類");
        eq("claude", r.login(), "login");
        eq("claude", r.usg(), "usg");
        eq(2, r.size(), "鍵の数");
        eq("-", Caps.parse("cap xcli login=- usg=-").login(), "- は「無し」と明示");
        ok(Caps.parse("cap curcli") != null && Caps.parse("cap curcli").size() == 0, "鍵が無くても種類の表は 1 つ");
        // 値は最初の = で切る（値に = があれば形の外＝その鍵だけ捨てる）
        ok(!Caps.parse("cap ccli usg=a=b").has("usg"), "値に = があれば無し");
        // 知らない鍵は捨てる（PC 版とそろえる）・鍵の形の外・値の無い欄は、その鍵だけ捨てる・重なりは先の、形の正しい物
        r = Caps.parse("cap gcli login=agy futurekey=1 Bad=1 9x=1 k=v= =x noeq usg=agy  usg=acp zzzz_unknown=a,b");
        eq("agy", r.login(), "login");
        eq("agy", r.usg(), "重なりは先の物を残す");
        ok(!r.has("futurekey") && !r.has("zzzz_unknown") && !r.has("k"), "知らない鍵は形が正しくても捨てる（段④以降の鍵も、知るまでは持たない）");
        ok(!r.has("Bad") && !r.has("9x") && !r.has("noeq"), "鍵の形の外・= の無い欄は捨てる");
        eq(2, r.size(), "持つのは知っている鍵だけ");
        eq("codex", Caps.parse("cap ccli usg=Bad usg=codex").usg(), "先が形の外なら、後の形の正しい物を使う");
        eq("codex", Caps.parse("cap ccli usg= usg=codex").usg(), "先が空でも同じ");
        eq(null, Caps.parse("cap ccli login=foo login=claude").login(), "先が形の正しい物（語として知らなくても）ならそれを残す＝知らない語は決め打ちへ");
        eq("claude", Caps.parse("cap ccli usg=claude usg=codex").usg(), "先の、形の正しい物");
        // 行ごと捨てるのは種類名の形が違う時・上限を超えた時だけ
        eq(null, Caps.parse("cap gemini login=claude"), "種類名が Conv の種類の形でない（末尾が cli でない）");
        eq(null, Caps.parse("cap Ccli login=claude"), "大文字");
        eq(null, Caps.parse("cap login=claude"), "種類名が無い（鍵を種類名と見ても cli で終わらない）");
        eq(null, Caps.parse("cap"), "種類名なし");
        eq(null, Caps.parse("caps ccli login=claude"), "別の行");
        eq(null, Caps.parse("cli kinds ccli"), "別の行");
        eq(null, Caps.parse(null), "null");
    }

    static void limits() {
        // 32 鍵まで（超えたら行ごと捨てる）・1 行 900 字まで
        StringBuilder k32 = new StringBuilder("cap ccli");
        for (int i = 0; i < 32; i++) k32.append(" k").append(i).append("=1");
        ok(Caps.parse(k32.toString()) != null, "32 鍵ちょうどは通す（知らない鍵も数える）");
        eq(0, Caps.parse(k32.toString()).size(), "知らない鍵は持たない");
        eq(null, Caps.parse(k32 + " k32=1"), "33 鍵は行ごと捨てる");
        StringBuilder dup = new StringBuilder("cap ccli");
        for (int i = 0; i < 33; i++) dup.append(" usg=claude");
        eq(null, Caps.parse(dup.toString()), "重なりも数える");
        // 語は 16 字まで＝900 字の行は文の鍵（b64）で作る
        String t900 = "cap ccli pd_ask_t=" + rep('A', 900 - "cap ccli pd_ask_t=".length());
        eq(900, t900.length(), "試験の行は 900 字");
        ok(Caps.parse(t900) != null && !Caps.parse(t900).has("pd_ask_t"), "900 字ちょうどは行を捨てない（長い文の鍵だけが無し扱い）");
        eq(null, Caps.parse(t900 + "A"), "901 字は行ごと捨てる");
        // 空白だけの重なり（二重の空白）は欄に数えない
        eq(1, Caps.parse("cap ccli    login=claude").size(), "二重の空白");
        // 64 種類まで（65 つ目の新しい種類は覚えない・同じ種類の上書きは通る）
        Caps.forget();
        for (int i = 0; i < 64; i++) ok(Caps.learnLine("cap k" + i + "cli login=claude"), "種類 " + i);
        eq(64, Caps.size(), "64 種類");
        ok(!Caps.learnLine("cap k64cli login=claude"), "65 つ目の新しい種類は覚えない");
        ok(Caps.learnLine("cap k0cli login=codex"), "覚えている種類の上書きは通る");
        eq("codex", Caps.login("k0cli"), "上書き");
        eq(null, Caps.of("k64cli"), "覚えていない");
        Caps.forget();
    }

    static String rep(char c, int n) {
        char[] a = new char[n];
        Arrays.fill(a, c);
        return new String(a);
    }

    /** 型ごとの読み方の試験で使う鍵（本物の KNOWN とは別＝段の鍵に頼らず bool・num・list・text の読み方を見る）。 */
    static final java.util.Set<String> ANY = new java.util.HashSet<>(Arrays.asList("on", "off", "two", "w", "big", "num", "zero", "lst", "bad", "up", "pdesc_t", "x_t", "x"));

    static Caps.Row any(String line) {
        return Caps.parse(line, ANY);
    }

    static void typed() {
        // 真偽・語・数・文・リスト（型は取り出す時に決める＝型違いは無し扱い）
        Caps.Row r = any("cap ccli on=1 off=0 two=2 w=abc_d-1 big=10000 num=9999 zero=0 lst=a,b,c1 bad=a,,b up=ABC pdesc_t=" + b64("許可の説明"));
        eq(Boolean.TRUE, r.bool("on"), "真偽 1");
        eq(Boolean.FALSE, r.bool("off"), "真偽 0");
        eq(null, r.bool("two"), "2 は真偽でない");
        eq(null, r.bool("w"), "語は真偽でない");
        eq("abc_d-1", r.word("w"), "語");
        eq(null, r.word("lst"), "リストは語でない");
        eq(Integer.valueOf(9999), r.num("num"), "数 9999");
        eq(Integer.valueOf(0), r.num("zero"), "数 0");
        eq(null, r.num("big"), "10000 は数でない（語にはなる）");
        ok(r.has("big") && "10000".equals(r.word("big")), "語の形なので持つ（語として読める）");
        eq(null, r.num("w"), "語は数でない");
        eq("[a, b, c1]", r.list("lst").toString(), "リスト");
        eq("[abc_d-1]", r.list("w").toString(), "1 つでもリスト");
        ok(!r.has("bad"), "空の項のあるリストは捨てる");
        ok(!r.has("up"), "大文字は語でない＝捨てる");
        eq("許可の説明", r.text("pdesc_t"), "文は b64url（パディングなし）");
        eq(null, r.text("on"), "文でない鍵は文として読まない");
        eq(null, r.word("pdesc_t"), "文の鍵は語として読まない");
        eq("[]", r.list("pdesc_t").toString(), "文の鍵はリストにならない");
        eq(null, r.word("nokey"), "無い鍵");
        // 文: 鍵名が _t の物だけ・UTF-8・120 字まで・パディング・形の外は捨てる
        eq("あ", any("cap ccli x_t=" + b64("あ")).text("x_t"), "1 字");
        eq(rep('あ', 120), any("cap ccli x_t=" + b64(rep('あ', 120))).text("x_t"), "120 字ちょうど");
        eq(null, any("cap ccli x_t=" + b64(rep('あ', 121))).text("x_t"), "121 字は無し扱い");
        ok(!any("cap ccli x_t=" + b64("あ") + "=").has("x_t"), "パディング付きは捨てる");
        ok(!any("cap ccli x_t=!!").has("x_t"), "b64url の外");
        ok(!any("cap ccli x_t=").has("x_t"), "空の文");
        ok(!any("cap ccli x_t=_w").has("x_t"), "UTF-8 でない中身は捨てる");
        ok(!any("cap ccli x_t=a,b").has("x_t"), "文にリストは無い");
        // _t で終わらない鍵に b64 を入れても文にはならない（語の形でなければ捨てる）
        ok(!any("cap ccli x=" + b64("あいう")).has("x") || any("cap ccli x=" + b64("あいう")).text("x") == null, "_t の無い鍵は文でない");
        ok(!any("cap ccli x_t=" + b64("a\nb")).has("x_t") && !any("cap ccli x_t=" + b64("a\tb")).has("x_t"), "制御の字（改行・タブ）の入った文は捨てる（画面に出す字）");
        ok(!Caps.parse("cap ccli on=1 w=abc").has("on"), "本物の KNOWN に無い鍵は捨てる（on・w）");
        // login・usg は決まった語だけ（知らない語・型違いは無し＝今までの決め打ち）
        eq(null, Caps.parse("cap ccli login=foo").login(), "知らない語");
        eq(null, Caps.parse("cap ccli login=1").login(), "知らない語（数）");
        eq(null, Caps.parse("cap ccli login=claude,codex").login(), "リストは型違い");
        eq(null, Caps.parse("cap ccli usg=Claude").login(), "別の鍵");
        eq(null, Caps.parse("cap ccli usg=gemini").usg(), "usg に gemini は無い");
        for (String g : new String[]{"claude", "codex", "gemini", "agy", "-"}) eq(g, Caps.parse("cap ccli login=" + g).login(), "login " + g);
        for (String g : new String[]{"claude", "codex", "agy", "acp", "-"}) eq(g, Caps.parse("cap ccli usg=" + g).usg(), "usg " + g);
    }

    static void store() {
        Caps.forget();
        eq(null, Caps.of("ccli"), "表が無い＝null");
        eq(null, Caps.login("ccli"), "login も null（今までの決め打ち）");
        eq(null, Caps.usg("ccli"), "usg も null");
        ok(Caps.learnLine("cap ccli login=claude usg=claude"), "覚える");
        ok(Caps.learnLine("cap gcli login=agy usg=agy"), "覚える");
        ok(Caps.learnLine("cap curcli usg=acp"), "覚える");
        eq("claude|agy|null", Caps.login("ccli") + "|" + Caps.login("gcli") + "|" + Caps.login("curcli"), "login");
        eq("claude|agy|acp", Caps.usg("ccli") + "|" + Caps.usg("gcli") + "|" + Caps.usg("curcli"), "usg");
        ok(!Caps.learnLine("cap gemini login=claude"), "形の外の行は覚えない");
        ok(!Caps.learnLine(null), "null");
        eq(3, Caps.size(), "3 種類");
        eq(null, Caps.login(null), "null の種類");
        Caps.forget();
        eq(0, Caps.size(), "接続が替われば忘れる");
        eq(null, Caps.of("ccli"), "忘れた");
    }

    static final int ACC = 0xFF123456, MUTED = 0xFF999999;

    /** サーバーの cli kinds の行（pc_remote.py の cli_kinds_line と同じ値・色は明るい画面・暗い画面の順）。 */
    static String kindsLine() {
        return "cli kinds ccli," + b64("Claude") + ",claude,B5532A,F6A284 xcli," + b64("Codex") + ",codex,1E6B47,7FD3A8 gcli,"
                + b64("Antigravity") + ",gemini,2B57B8,9DB8F5 curcli," + b64("Cursor") + ",curcli,3F3F46,D4D4D8 qwencli," + b64("Qwen Code")
                + ",qwencli,5B3CC4,B9A6F5 opencli," + b64("OpenCode") + ",opencli,0F6E66,5EEAD4 goosecli," + b64("Goose")
                + ",goosecli,6B4E16,E0C47A kimicli," + b64("Kimi") + ",kimicli,9D174D,F9A8D4";
    }

    /** 見た目の元（名前・担当・色）を全部並べた字。 */
    static String look() {
        StringBuilder sb = new StringBuilder();
        for (String k : new String[]{"ccli", "xcli", "gcli", "claude", "gemini", "codex", "local", "xyz", "", null}) {
            sb.append(k).append(':').append(Conv.agentName(k)).append('/').append(Conv.liveSrc(k)).append(' ');
        }
        for (String s : new String[]{"claude", "codex", "gemini", "antigravity", "local", "xyz", "", null}) {
            sb.append(s).append(':').append(Conv.srcName(s)).append('/').append(Integer.toHexString(Conv.srcColor(s, false, ACC, MUTED))).append('/')
                    .append(Integer.toHexString(Conv.srcColor(s, true, ACC, MUTED))).append(' ');
        }
        return sb.toString();
    }

    /** 見た目（色・名前・並び）は表があってもなくても同じ。 */
    static void same() {
        Conv.forgetKinds();
        Caps.forget();
        String legacy = look();
        // LEGACY の値そのもの（今までの決め打ち）
        eq("Claude/claude", Conv.agentName("ccli") + "/" + Conv.liveSrc("ccli"), "表なし ccli");
        eq("Codex/codex", Conv.agentName("xcli") + "/" + Conv.liveSrc("xcli"), "表なし xcli");
        eq("Antigravity/gemini", Conv.agentName("gcli") + "/" + Conv.liveSrc("gcli"), "表なし gcli");
        eq(ACC, Conv.srcColor("claude", false, ACC, MUTED), "表なし claude は組の色");
        eq(0xFF1E6B47, Conv.srcColor("codex", false, ACC, MUTED), "表なし codex 明");
        eq(0xFF7FD3A8, Conv.srcColor("codex", true, ACC, MUTED), "表なし codex 暗");
        eq(0xFF2B57B8, Conv.srcColor("gemini", false, ACC, MUTED), "表なし gemini 明");
        eq(0xFF9DB8F5, Conv.srcColor("antigravity", true, ACC, MUTED), "表なし antigravity 暗");
        eq("Gemini", Conv.srcName("gemini"), "表なし gemini の係の名前");
        eq(0xFF999999, Conv.srcColor("xyz", true, ACC, MUTED), "知らない係は薄い字");
        // サーバーの表（cli kinds）を覚えた後も同じ
        List<Conv.Kind> ks = Conv.cliKinds(kindsLine());
        eq(8, ks.size(), "受け口の表の種類");
        Conv.learnKinds(ks);
        eq(legacy, look(), "cli kinds を覚えても ccli・xcli・gcli と係の見た目は同じ");
        eq("Claude/claude", Conv.agentName("ccli") + "/" + Conv.liveSrc("ccli"), "表あり ccli");
        eq(ACC, Conv.srcColor("claude", true, ACC, MUTED), "表あり claude は組の色（受け口の表の B5532A／F6A284 は使わない）");
        // 新しい ACP の種類は表から（今まで通り）
        eq("Cursor|Qwen Code|Kimi", Conv.agentName("curcli") + "|" + Conv.agentName("qwencli") + "|" + Conv.agentName("kimicli"), "新しい種類の名前");
        eq(0xFF5B3CC4, Conv.srcColor("qwencli", false, ACC, MUTED), "新しい種類の色");
        // cap の行（clicap）を覚えても同じ（段①は覚えるだけ）
        for (String l : new String[]{"cap ccli login=claude usg=claude", "cap xcli login=codex usg=codex", "cap gcli login=agy usg=agy", "cap curcli usg=acp"}) {
            ok(Caps.learnLine(l), l);
        }
        eq(legacy, look(), "cap を覚えても見た目は同じ");
        Caps.forget();
        eq(legacy, look(), "忘れても同じ");
        // 表が先: サーバーの表の色・名前が違えば表が使われる（担当の名前の Gemini と Claude の組の色は別）
        Conv.forgetKinds();
        Conv.learnKinds(Conv.cliKinds("cli kinds xcli," + b64("Codex 2") + ",codex,112233,445566 gcli," + b64("AG") + ",gemini,AABBCC,DDEEFF ccli," + b64("C") + ",claude,010203,040506"));
        eq("Codex 2|AG|C", Conv.agentName("xcli") + "|" + Conv.agentName("gcli") + "|" + Conv.agentName("ccli"), "表が先（名前）");
        eq(0xFF112233, Conv.srcColor("codex", false, ACC, MUTED), "表が先（codex の色）");
        eq(0xFFDDEEFF, Conv.srcColor("gemini", true, ACC, MUTED), "表が先（gemini の色）");
        eq(0xFFAABBCC, Conv.srcColor("antigravity", false, ACC, MUTED), "antigravity の係も gemini の色");
        eq(ACC, Conv.srcColor("claude", false, ACC, MUTED), "claude の色は表があっても組の色");
        eq("Codex 2", Conv.srcName("codex"), "表が先（係の名前）");
        eq("Gemini", Conv.srcName("gemini"), "gemini の係の名前は今まで通り（表の gcli は種類の名前）");
        Conv.forgetKinds();
        eq(legacy, look(), "表を忘れれば LEGACY");
    }

    /** 段③の鍵（perm・pk・ask・pd_*_t）: 形・語の絞り・知らない語は外す・全部知らない語は無し扱い・文の上限。 */
    static void known() {
        Caps.Row r = Caps.parse("cap ccli perm=ask,auto,plan pk=allow_once,allow_session,allow_always,reject_once,reject_always ask=choice,text,multi"
                + " pd_ask_t=" + b64("毎回聞きます") + " pd_auto_t=" + b64("自動の説明") + " pd_plan_t=" + b64("計画の説明"));
        eq("[ask, auto, plan]", String.valueOf(r.perm()), "perm");
        eq("[allow_once, allow_session, allow_always, reject_once, reject_always]", String.valueOf(r.pk()), "pk");
        eq("[choice, text, multi]", String.valueOf(r.ask()), "ask");
        eq("毎回聞きます|自動の説明|計画の説明", r.permText("ask") + "|" + r.permText("auto") + "|" + r.permText("plan"), "型ごとの説明");
        eq(null, r.permText("edits"), "知らない型の説明は無し");
        eq(null, r.permText(null), "null");
        eq(6, r.size(), "段③の鍵は全部持つ");
        eq(19, Caps.KNOWN.size(), "知っている鍵は 19（login・usg・perm・pk・ask・pd_*_t 3 つ＝段①〜③の 8 と、段⑤の side・diff・plan・topen・mdl・sl・cont・orch・stop・files・q の 11）");
        // 部分集合・並びはサーバーの物・重なる語は 1 つ・知らない語は外す
        eq("[plan, ask]", String.valueOf(Caps.parse("cap ccli perm=plan,ask,yolo,ask").perm()), "perm は受け口の並び・知らない語と重なりは外す");
        eq("[allow_once]", String.valueOf(Caps.parse("cap ccli pk=allow_once,evil").pk()), "pk の知らない語は外す");
        eq("[reject_always]", String.valueOf(Caps.parse("cap ccli pk=reject_always").pk()), "13 字の語も通る");
        eq("[choice]", String.valueOf(Caps.parse("cap ccli ask=choice").ask()), "ask 1 つ");
        eq("[]", String.valueOf(Caps.parse("cap ccli ask=-").ask()), "ask=- は問いが無い（空・null でない）");
        // 全部知らない語・型違い・無い鍵は null（＝今までの決め打ち）
        eq(null, Caps.parse("cap ccli perm=yolo,edits").perm(), "知らない語だけ＝無し扱い");
        eq(null, Caps.parse("cap ccli perm=").perm(), "空");
        eq(null, Caps.parse("cap ccli perm=ASK").perm(), "大文字は語でない");
        eq(null, Caps.parse("cap ccli pk=-").pk(), "pk に - は無い");
        eq(null, Caps.parse("cap ccli ask=bogus").ask(), "ask の知らない語");
        eq(null, Caps.parse("cap ccli").perm(), "鍵が無い perm");
        eq(null, Caps.parse("cap ccli").pk(), "鍵が無い pk");
        eq(null, Caps.parse("cap ccli").ask(), "鍵が無い ask");
        eq(null, Caps.parse("cap ccli").permText("auto"), "鍵が無い説明");
        // 説明は文の鍵＝b64url・120 字まで・制御の字なし。形の外ならその鍵だけ捨てる（ほかの鍵は残す）
        r = Caps.parse("cap ccli perm=ask pd_auto_t=" + b64(rep('あ', 121)) + " pd_ask_t=" + b64("ok") + " pd_plan_t=" + b64("改\n行"));
        eq(null, r.permText("auto"), "121 字は無し扱い");
        eq("ok", r.permText("ask"), "ほかの鍵は残る");
        eq(null, r.permText("plan"), "制御の字");
        eq("[ask]", String.valueOf(r.perm()), "perm も残る");
        eq(rep('あ', 120), Caps.parse("cap ccli pd_auto_t=" + b64(rep('あ', 120))).permText("auto"), "120 字ちょうど");
        // 説明の鍵に語やリストを入れても文にならない
        eq(null, Caps.parse("cap ccli pd_auto_t=a,b").permText("auto"), "文にリストは無い");
        eq(null, Caps.parse("cap ccli pd_auto_t=!!").permText("auto"), "b64url の外");
        Caps.forget();
    }

    // ---- 下のバーの使用量の担当（StatusLine.usageService）を、表の usg の群の語で引く

    /** 表が無い時の決め打ちの答えを全部並べた字（表を覚えても同じになるはずの物）。 */
    static String usageAnswers() {
        StringBuilder sb = new StringBuilder();
        for (String k : new String[]{null, "ccli", "xcli", "gcli", "claude", "codex", "gemini", "local", "curcli", "qwencli", "zzz"}) {
            sb.append(k).append('=').append(StatusLine.usageService(false, k, false, null)).append(' ');
        }
        for (String s : new String[]{null, "", "claude", "codex", "gemini", "antigravity", "local", "curcli", "qwencli", "zzz"}) {
            sb.append("src ").append(s).append('=').append(StatusLine.usageService(false, null, true, s)).append(' ');
        }
        sb.append("listing=").append(StatusLine.usageService(true, "xcli", true, "codex")).append(" unknown=").append(StatusLine.usageService(false, null, false, "claude"));
        return sb.toString();
    }

    static void usage() {
        Conv.forgetKinds();
        Caps.forget();
        String legacy = usageAnswers();
        eq(0, StatusLine.usageService(true, null, false, null), "一覧は Claude（今まで通り）");
        eq(1, StatusLine.usageService(false, "xcli", false, null), "表なし xcli は Codex");
        eq(2, StatusLine.usageService(false, null, true, "antigravity"), "表なし antigravity は 2");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, "curcli", false, null), "表なしの新しい種類は出ない");
        // 群の語 → 番号（端末が持つ表）
        eq(0, StatusLine.groupService("claude"), "claude");
        eq(1, StatusLine.groupService("codex"), "codex");
        eq(2, StatusLine.groupService("agy"), "agy");
        eq(StatusLine.NO_SERVICE, StatusLine.groupService("acp"), "acp は今の NO_SERVICE");
        eq(StatusLine.NO_SERVICE, StatusLine.groupService("-"), "- は NO_SERVICE");
        eq(StatusLine.NO_SERVICE, StatusLine.groupService("zzz"), "知らない語");
        eq(StatusLine.NO_SERVICE, StatusLine.groupService(null), "null");
        // サーバーの本当の表（種類・担当・色と usg）を覚えても答えは同じ（見た目と出る数は今と同じ）
        Conv.learnKinds(Conv.cliKinds(kindsLine()));
        for (String l : new String[]{"cap ccli login=claude usg=claude", "cap xcli login=codex usg=codex", "cap gcli login=agy usg=agy", "cap curcli usg=acp",
                "cap qwencli usg=acp", "cap opencli usg=acp", "cap goosecli usg=acp", "cap kimicli usg=acp"}) {
            ok(Caps.learnLine(l), l);
        }
        eq(legacy, usageAnswers(), "表あり／なしで答えが同じ");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, "curcli", false, null), "新しい ACP の種類は今と同じく出ない");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, true, "qwencli"), "新しい ACP の種類の会話も出ない");
        eq(2, StatusLine.usageBar(false, "gcli", false, null, true, null).service, "usageBar も同じ");
        eq(1, StatusLine.usageBar(false, null, true, "codex", true, null).service, "会話の係から引いても同じ");
        // 表が先: 群の語を替えた表はそのとおりに（種類でも担当でも）
        ok(Caps.learnLine("cap ccli usg=codex"), "覚え直し");
        eq(1, StatusLine.usageService(false, "ccli", false, null), "表が先（種類）");
        eq(1, StatusLine.usageService(false, null, true, "claude"), "表が先（係 claude は ccli の表）");
        eq(0, StatusLine.usageService(true, "ccli", true, "claude"), "一覧は表に依らず Claude");
        ok(Caps.learnLine("cap qwencli usg=agy"), "ACP の種類が群を言えば出る");
        eq(2, StatusLine.usageService(false, "qwencli", false, null), "表が先（新しい種類）");
        eq(2, StatusLine.usageService(false, null, true, "qwencli"), "表が先（新しい種類の会話）");
        ok(Caps.learnLine("cap gcli usg=-"), "枠が無い");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, "gcli", false, null), "usg=- は出さない");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, true, "antigravity"), "antigravity の係も gcli の表");
        // 表はあるが usg の鍵が無い・知らない語＝今までの決め打ち
        ok(Caps.learnLine("cap xcli login=codex"), "usg が無い表");
        eq(1, StatusLine.usageService(false, "xcli", false, null), "usg が無ければ決め打ち");
        ok(Caps.learnLine("cap gcli usg=gemini"), "知らない群の語");
        eq(2, StatusLine.usageService(false, "gcli", false, null), "知らない語は決め打ち");
        // 会話が見つからない間・ローカルは表に依らず出さない
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, false, "claude"), "見つからない間は出さない");
        eq(StatusLine.NO_SERVICE, StatusLine.usageService(false, null, true, "local"), "ローカルは出さない");
        Caps.forget();
        Conv.forgetKinds();
        eq(legacy, usageAnswers(), "忘れれば決め打ち");
    }

    // ---- 新しい会話の画面の権限の説明（NewConvLogic.permNote）は、表の pd_*_t が先・無ければ今の直書き（LEGACY）

    static final String CL = "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます";
    static final String CX = "作業場所の中は聞かずに進みます。外・ネットは聞きます";
    static final String AG = "編集と安全な命令は聞かずに進み、元に戻せない物は聞きます";

    static String notes() {
        StringBuilder sb = new StringBuilder();
        for (String k : new String[]{"ccli", "xcli", "gcli", "curcli", "zzz", null}) {
            for (String p : new String[]{"ask", "auto", "plan", "edits", null}) {
                sb.append(k).append('/').append(p).append('=').append(NewConvLogic.permNote(p, k)).append('\n');
            }
        }
        return sb.toString();
    }

    static void permNote() {
        Caps.forget();
        String legacy = notes();
        eq(CL, NewConvLogic.permNote("auto", "ccli"), "表なし Claude");
        eq(CX, NewConvLogic.permNote("auto", "xcli"), "表なし Codex");
        eq(AG, NewConvLogic.permNote("auto", "gcli"), "表なし Antigravity");
        eq(null, NewConvLogic.permNote("ask", "ccli"), "表なし ask は出さない");
        eq(null, NewConvLogic.permNote("plan", "gcli"), "表なし plan は出さない");
        eq(null, NewConvLogic.permNote("edits", "ccli"), "知らない型は出さない");
        eq(null, NewConvLogic.permNote(null, "ccli"), "型 null");
        ok(NewConvLogic.permNote("auto", "zzz") != null && !NewConvLogic.permNote("auto", "zzz").contains("規則"), "表なしで知らない AI は頭の一文だけ（今まで通り）");
        eq(NewConvLogic.legacyNote("auto", "ccli"), NewConvLogic.permNote("auto", "ccli"), "LEGACY の関数と同じ");
        // サーバーが LEGACY と同じ字を言えば、表あり／なしで同じ（サーバーへ一字も変えずに移した直書き）
        ok(Caps.learnLine("cap ccli pd_auto_t=" + b64(CL)), "ccli");
        ok(Caps.learnLine("cap xcli pd_auto_t=" + b64(CX)), "xcli");
        ok(Caps.learnLine("cap gcli pd_auto_t=" + b64(AG)), "gcli");
        eq(legacy, notes(), "表あり／なしで同じ字");
        // 表が先
        ok(Caps.learnLine("cap ccli pd_ask_t=" + b64("毎回聞く説明") + " pd_auto_t=" + b64("表の自動") + " pd_plan_t=" + b64("表の計画")), "表を替える");
        eq("毎回聞く説明", NewConvLogic.permNote("ask", "ccli"), "表の ask");
        eq("表の自動", NewConvLogic.permNote("auto", "ccli"), "表の auto");
        eq("表の計画", NewConvLogic.permNote("plan", "ccli"), "表の plan");
        eq(CX, NewConvLogic.permNote("auto", "xcli"), "ほかの種類は別の表");
        // 表はあるがその型の説明が無い＝LEGACY・新しい種類で説明が無い ask・plan は説明なしで型だけ
        ok(Caps.learnLine("cap curcli pd_plan_t=" + b64("Cursor の計画")), "ACP の種類");
        eq("Cursor の計画", NewConvLogic.permNote("plan", "curcli"), "新しい種類の表の説明");
        eq(null, NewConvLogic.permNote("ask", "curcli"), "新しい種類で説明が無ければ説明なし（型だけ出す）");
        eq(NewConvLogic.legacyNote("auto", "curcli"), NewConvLogic.permNote("auto", "curcli"), "説明の無い型は LEGACY");
        ok(Caps.learnLine("cap xcli perm=ask,auto"), "説明の鍵が無い表");
        eq(CX, NewConvLogic.permNote("auto", "xcli"), "説明の鍵が無ければ LEGACY");
        // 長すぎる説明は捨てて LEGACY
        ok(Caps.learnLine("cap gcli pd_auto_t=" + b64(rep('あ', 121))), "長すぎる");
        eq(AG, NewConvLogic.permNote("auto", "gcli"), "長すぎる説明は無し扱い＝LEGACY");
        Caps.forget();
        eq(legacy, notes(), "忘れれば LEGACY");
    }

    // ---- 種類ごとの決め打ち（オーケストラ・モデルの替え方・右のサイドバー・新しい会話の「/」・種類ごとの既定と会話ごとの can）を表へ

    static final String L5 = "local_00000001-0000-4000-8000-000000000001";

    static Conv.Item live5(String marks, String src) {
        List<Conv.Item> l = Conv.sessions("sessions " + L5 + "," + b64("題") + ",1000," + marks + ",-," + src);
        if (l == null) throw new AssertionError("一覧が読めない: " + marks + "/" + src);
        return l.get(0);
    }

    /**
     * サーバーの一本の表（pc-remote/testdata/cap_table.tsv＝サーバーの試験が cap_values の全種類の実際の出力と照らす）の「cap …」の行。
     * 手で作った値ではなく、サーバーが今出す値で表あり／なしを比べるため。
     */
    static List<String> tableRows(String root) throws Exception {
        java.io.File f = new java.io.File(root, "pc-remote/testdata/cap_table.tsv");
        List<String> out = new ArrayList<>();
        for (String l : java.nio.file.Files.readAllLines(f.toPath(), StandardCharsets.UTF_8)) {
            if (l.startsWith("cap ")) out.add(l);
        }
        return out;
    }

    /**
     * サーバーの一本の表（段④の pc-remote/testdata/can_table.tsv）の、サーバーが起こした CLI の会話の can の語（{Claude・Codex・Antigravity の CLI の会話, 新しい種類（ACP の担当）の CLI の会話}）。
     * 会話ごとの can はサーバーが実際に言う物（ACP の担当は「ターミナルで開く」を言わない等）で比べる＝表の差だけを見る。
     */
    static String[] liveCanWords(String root) throws Exception {
        String[] out = new String[2];
        for (String l : java.nio.file.Files.readAllLines(new java.io.File(root, "pc-remote/testdata/can_table.tsv").toPath(), StandardCharsets.UTF_8)) {
            String[] f = l.split("\t", -1);
            if (f.length < 4) continue;
            String[] can = f[3].split(" ");
            if (f[0].equals("live|clisay=1|desk=1|agy=1")) out[0] = can[can.length - 1];
            if (f[0].equals("live_acp|clisay=1|desk=1|agy=1")) out[1] = can[can.length - 1];
        }
        ok(out[0] != null && out[1] != null, "can の表に生きた CLI の会話の行がある");
        return out;
    }

    /** 表あり／なしで比べる判断を、種類ごと・判断ごとに並べた物（キー＝「種類 判断」）。words＝liveCanWords。 */
    static java.util.TreeMap<String, String> decide(List<String> kinds, String[] words) {
        java.util.TreeMap<String, String> m = new java.util.TreeMap<>();
        for (String k : kinds) {
            m.put(k + " オーケストラ", NewConvLogic.orchKind(k) + "" + NewConvLogic.orchWords(k) + NewConvLogic.orchOptions(k) + NewConvLogic.withOrch("boost", "はじめ", k)
                    + NewConvLogic.orchNorm("swarm", k) + NewConvLogic.orchNeedsText("boost", " ", k));
            m.put(k + " 新しい会話の「/」", String.valueOf(NewConvLogic.slashNew(k)));
            m.put(k + " モデルの替え方", String.valueOf(Model.howOk(k)));
            m.put(k + " サイドバーの項目", Arrays.toString(Side.sections(false, k)));
            m.put(k + " タスクの見出し（タスクがある時）", String.valueOf(Side.sections(true, k).length - Side.sections(false, k).length == 1));
            m.put(k + " 使用量のカード", String.valueOf(Side.ctxShown(k)));
            Can.forget();
            ok(Can.learnLine("can " + L5 + " " + (Arrays.asList("ccli", "xcli", "gcli").contains(k) ? words[0] : words[1])), "can");   // サーバーが実際に言う can
            Conv.Item it = live5("al", Conv.liveSrc(k));   // サーバーが起こした CLI の会話
            for (String w : new String[]{"model", "stop", "files", "topen", "slash", "send", "perm"}) m.put(k + " この会話の " + w, String.valueOf(it.can(w)));
            Can.forget();
        }
        return m;
    }

    /**
     * 表あり／なし（今の決め打ち）で判断が違う物のうち、**報告済みの変化**。これ以外が出たら試験が落ちる（報告する）。
     * 新しい種類（ACP の担当）: 「/」の一覧を持たない＝新しい会話・会話の「/」は出さない（今は頼んで「『/』の一覧を取り込み中です…」が出続ける）。
     * gcli・ACP の担当: 変わったファイル・ターミナルの出力の見出しは中身が無い＝出さない（表の diff=0・side に term なし）。
     * Antigravity: 詳細の使用量のカードは中身が無い＝出さない（表の side=-）。
     */
    static final String[] REPORTED_CHANGES = {
            "curcli 新しい会話の「/」", "curcli この会話の slash", "curcli サイドバーの項目",
            "qwencli 新しい会話の「/」", "qwencli この会話の slash", "qwencli サイドバーの項目",
            "opencli 新しい会話の「/」", "opencli この会話の slash", "opencli サイドバーの項目",
            "goosecli 新しい会話の「/」", "goosecli この会話の slash", "goosecli サイドバーの項目",
            "kimicli 新しい会話の「/」", "kimicli この会話の slash", "kimicli サイドバーの項目",
            "gcli サイドバーの項目"};   // Antigravity も使った量を送る（表の side=ctx）＝使用量のカードの差は無くなった

    /**
     * 報告済みの一覧に無かった変化（要確認・親へ報告済み）: 表の side に todo が無い種類（Codex・Antigravity・新しい種類）は、会話にタスクがあってもタスクの見出しを出さない
     * （今は中身がある時だけ出る）。サーバーの表はこれらの種類にタスク（todo）が無いと言っている＝実際には中身が来ない見込み。
     */
    static final String[] UNREPORTED_CHANGES = {
            "xcli タスクの見出し（タスクがある時）", "gcli タスクの見出し（タスクがある時）", "curcli タスクの見出し（タスクがある時）",
            "qwencli タスクの見出し（タスクがある時）", "opencli タスクの見出し（タスクがある時）", "goosecli タスクの見出し（タスクがある時）",
            "kimicli タスクの見出し（タスクがある時）"};

    /** 段⑤の判断を全部並べた字（表あり／なしの比べに使う）。 */
    static String decisions() {
        StringBuilder b = new StringBuilder();
        for (String k : new String[]{"ccli", "xcli", "gcli", "curcli"}) {
            b.append(k).append(':').append(NewConvLogic.orchKind(k)).append(NewConvLogic.orchWords(k)).append(NewConvLogic.orchOptions(k))
                    .append(NewConvLogic.slashNew(k)).append(Model.howOk(k)).append(Arrays.toString(Side.sections(true, k)))
                    .append(Arrays.toString(Side.sections(false, k))).append(Side.ctxShown(k));
            b.append(NewConvLogic.withOrch("boost", "はじめ", k)).append(NewConvLogic.orchNorm("swarm", k)).append(NewConvLogic.orchNeedsText("boost", " ", k)).append('|');
        }
        for (String h : new String[]{"claude", "ccli", "xcli", "gcli", "no", "zzz", "curcli"}) b.append(Model.howOk(h));
        for (String w : new String[]{"model", "stop", "files", "topen", "slash", "send", "perm"}) {
            Conv.Item it = live5("al", "claude");
            b.append(it.can(w));
        }
        return b.toString();
    }

    static void step5(String root) throws Exception {
        Caps.forget();
        // 読み: 型どおり・「-」＝明示の無し・知らない語は外す・全部知らない語や型違いは無し扱い（null＝今の決め打ち）
        Caps.Row r = Caps.parse("cap gcli side=ctx,todo,term diff=1 plan=0 topen=attach,resume,fork mdl=table sl=new,conv cont=resume orch=boost,swarm stop=1 files=0 q=srv");
        eq(11, r.size(), "段⑤の鍵は全部持つ");
        eq("[ctx, todo, term]", String.valueOf(r.side()), "side");
        eq(Boolean.TRUE, r.diff(), "diff");
        eq(Boolean.FALSE, r.plan(), "plan");
        eq("[attach, resume, fork]", String.valueOf(r.topen()), "topen");
        eq("table", r.mdl(), "mdl");
        eq("[new, conv]", String.valueOf(r.sl()), "sl");
        eq("resume", r.cont(), "cont");
        eq("[boost, swarm]", String.valueOf(r.orch()), "orch");
        eq(Boolean.TRUE, r.stop(), "stop");
        eq(Boolean.FALSE, r.files(), "files");
        eq("srv", r.q(), "q");
        r = Caps.parse("cap curcli side=- topen=- sl=- orch=-");
        eq("[]|[]|[]|[]", r.side() + "|" + r.topen() + "|" + r.sl() + "|" + r.orch(), "「-」は空（明示の無し・null でない）");
        r = Caps.parse("cap curcli side=ctx,bogus topen=attach,evil sl=conv,xx orch=ultra,a-b,ultra");
        eq("[ctx]|[attach]|[conv]|[ultra]", r.side() + "|" + r.topen() + "|" + r.sl() + "|" + r.orch(), "知らない語・重なりは外す（orch は [a-z0-9_] の語だけ）");
        r = Caps.parse("cap curcli side=bogus topen=evil sl=xx orch=a-b mdl=zzz cont=zzz q=zzz diff=2 plan=x stop=yes files=ctx");
        eq("null|null|null|null", r.side() + "|" + r.topen() + "|" + r.sl() + "|" + r.orch(), "全部知らない語＝無し扱い");
        eq("null", String.valueOf(Caps.parse("cap curcli orch=ultra,Bad").orch()), "大文字の入った値は形の外＝その鍵だけ捨てる");
        eq("null|null|null|null|null|null|null", r.mdl() + "|" + r.cont() + "|" + r.q() + "|" + r.diff() + "|" + r.plan() + "|" + r.stop() + "|" + r.files(), "知らない語・型違いは無し扱い");
        r = Caps.parse("cap curcli mdl=table,session q=srv,own diff=1,0");
        eq("null|null|null", r.mdl() + "|" + r.q() + "|" + r.diff(), "リストは型違い");
        r = Caps.parse("cap curcli");
        eq("null|null|null|null|null|null|null|null|null|null|null", r.side() + "|" + r.diff() + "|" + r.plan() + "|" + r.topen() + "|" + r.mdl() + "|" + r.sl() + "|"
                + r.cont() + "|" + r.orch() + "|" + r.stop() + "|" + r.files() + "|" + r.q(), "鍵が無い＝全部 null");
        for (String m : new String[]{"table", "session", "none"}) eq(m, Caps.parse("cap ccli mdl=" + m).mdl(), "mdl " + m);
        for (String m : new String[]{"srv", "own", "none"}) eq(m, Caps.parse("cap ccli q=" + m).q(), "q " + m);
        for (String m : new String[]{"resume", "none"}) eq(m, Caps.parse("cap ccli cont=" + m).cont(), "cont " + m);

        // 表あり／なしで判断を比べる（サーバーが今出す値＝サーバーの試験が実際の出力と照らす一本の表 pc-remote/testdata/cap_table.tsv の全種類）
        Caps.forget();
        Conv.forgetKinds();
        Conv.learnKinds(Conv.cliKinds(kindsLine()));
        String legacy = decisions();
        List<String> rows = tableRows(root);
        List<String> kinds = new ArrayList<>();
        for (String l : rows) kinds.add(l.split(" ")[1]);
        eq("[ccli, xcli, gcli, curcli, qwencli, opencli, goosecli, kimicli]", kinds.toString(), "表は受け口の全種類");
        String[] words = liveCanWords(root);
        java.util.TreeMap<String, String> without = decide(kinds, words);
        for (String l : rows) ok(Caps.learnLine(l), l);
        java.util.TreeMap<String, String> with = decide(kinds, words);
        List<String> changed = new ArrayList<>();
        for (String k : without.keySet()) if (!without.get(k).equals(with.get(k))) changed.add(k);
        List<String> want = new ArrayList<>(Arrays.asList(REPORTED_CHANGES));
        want.addAll(Arrays.asList(UNREPORTED_CHANGES));
        java.util.Collections.sort(want);
        eq(want.toString(), changed.toString(), "表あり／なしで違う判断は報告済みの変化（と下の未報告）だけ");
        Conv.forgetKinds();
        ok(NewConvLogic.orchKind("gcli") && !NewConvLogic.orchKind("ccli") && !NewConvLogic.orchKind("xcli"), "表でもオーケストラは gcli だけ（受け口が今出す値）");
        eq("[boost, swarm]", String.valueOf(NewConvLogic.orchWords("gcli")), "gcli の語");
        eq("[0, 1, 2, 3, 4]", Arrays.toString(Side.sections(true, "ccli")), "ccli の項目");
        Caps.forget();
        eq(legacy, decisions(), "忘れれば今の決め打ち");
        ok(NewConvLogic.orchKind("gcli") && !NewConvLogic.orchKind("ccli") && !NewConvLogic.orchKind("curcli"), "表なしは今まで通り gcli だけ");
        eq("[null, boost, swarm]", String.valueOf(NewConvLogic.orchOptions("gcli")), "表なしの釦は なし・boost・swarm");
        eq("/boost はじめ", NewConvLogic.withOrch("boost", "はじめ", "gcli"), "表なしの頭");
        ok(Model.howOk("claude") && Model.howOk("no") && Model.howOk("ccli") && Model.howOk("xcli") && Model.howOk("gcli") && Model.howOk("curcli")
                && !Model.howOk("zzz") && !Model.howOk("Ccli") && !Model.howOk(null), "表なしの替え方は今まで通り（決まった語と CLI の種類の形）");

        // orch が gcli 以外にも効く・gcli に無い語は出さない・語の字
        ok(Caps.learnLine("cap xcli orch=boost,ultra_2"), "xcli に出す");
        ok(Caps.learnLine("cap curcli orch=swarm"), "新しい ACP の種類に出す");
        ok(Caps.learnLine("cap gcli orch=-"), "gcli は出さない");
        ok(NewConvLogic.orchKind("xcli") && NewConvLogic.orchKind("curcli") && !NewConvLogic.orchKind("gcli") && !NewConvLogic.orchKind("ccli"), "表の orch が先（gcli 固定でない）");
        eq("[null, boost, ultra_2]", String.valueOf(NewConvLogic.orchOptions("xcli")), "xcli の釦");
        eq("/ultra_2 はじめ", NewConvLogic.withOrch("ultra_2", "はじめ", "xcli"), "表の語の頭");
        eq("はじめ", NewConvLogic.withOrch("swarm", "はじめ", "xcli"), "その種類に無い語はなし");
        eq("はじめ", NewConvLogic.withOrch("boost", "はじめ", "gcli"), "orch=- の種類は出さない＝付けない");
        eq(null, NewConvLogic.orchNorm("boost", "gcli"), "orch=- の gcli に boost は無い");
        ok(NewConvLogic.orchNeedsText("ultra_2", "  ", "xcli") && !NewConvLogic.orchNeedsText("ultra_2", "調べて", "xcli") && !NewConvLogic.orchNeedsText("swarm", "", "xcli"),
                "文が要るのは、その種類の語を選んでいる時だけ");
        eq("Ultra_2|Boost|Swarm（枠を多く使う）|なし", NewConvLogic.orchLabel("ultra_2") + "|" + NewConvLogic.orchLabel("boost") + "|" + NewConvLogic.orchLabel("swarm") + "|" + NewConvLogic.orchLabel(null), "釦の字");
        eq("/boost はじめ", NewConvLogic.withOrch("boost", "はじめ"), "種類を言わない呼び方は今までの語（boost・swarm）");

        // mdl=none: モデルの替え方を通さない（サーバーが通す型と食い違わせない）・none でなければ通す
        Caps.forget();
        ok(Caps.learnLine("cap ccli mdl=table") && Caps.learnLine("cap curcli mdl=none") && Caps.learnLine("cap xcli mdl=session") && Caps.learnLine("cap gcli"), "mdl の表");
        ok(Model.howOk("ccli") && Model.howOk("xcli") && Model.howOk("gcli") && !Model.howOk("curcli"), "none の種類だけ通さない（session・鍵が無いは通す）");
        ok(Model.howOk("claude") && Model.howOk("no"), "決まった語は表に関わらず通す");
        ok(!Model.howOk("zzz") && !Model.howOk("ccli2") && !Model.howOk(""), "種類の形でない語は通さない");
        eq("[" + L5 + ", ccli]", Arrays.toString(Model.cmt("cmt " + L5 + " ccli")), "cmt ccli");
        eq(null, Model.cmt("cmt " + L5 + " curcli"), "mdl=none の種類の cmt は通さない（モデルの札を出さない）");
        eq("[" + L5 + ", no]", Arrays.toString(Model.cmt("cmt " + L5 + " no")), "no は通す");
        eq(null, Model.cmt("cmt " + L5 + " zzz"), "形の外");
        eq(null, Model.cmt("cmt " + L5 + " Ccli"), "形の外（大文字）");
        Caps.forget();
        eq("[" + L5 + ", curcli]", Arrays.toString(Model.cmt("cmt " + L5 + " curcli")), "表が無ければ今まで通り通す（CLI の種類の形）");

        // sl: 新しい会話の「/」
        ok(Caps.learnLine("cap ccli sl=new,conv") && Caps.learnLine("cap xcli sl=conv") && Caps.learnLine("cap gcli sl=-") && Caps.learnLine("cap curcli sl=new") && Caps.learnLine("cap qwencli"), "sl の表");
        ok(NewConvLogic.slashNew("ccli") && !NewConvLogic.slashNew("xcli") && !NewConvLogic.slashNew("gcli") && NewConvLogic.slashNew("curcli") && NewConvLogic.slashNew("qwencli"),
                "新しい会話の「/」は sl に new がある種類だけ（鍵が無い種類・表が無い種類は今まで通り出す）");
        ok(NewConvLogic.slashNew("zzzcli") && NewConvLogic.slashNew(null), "表が無い種類は今まで通り");

        // side・diff: 右のサイドバーの項目
        Caps.forget();
        eq("[0, 1, 2, 3, 4]|[0, 1, 2, 4]|true", Arrays.toString(Side.sections(true, "ccli")) + "|" + Arrays.toString(Side.sections(false, "ccli")) + "|" + Side.ctxShown("ccli"), "表なしは今まで通り");
        eq("[0, 1, 2, 3, 4]", Arrays.toString(Side.sections(true, null)), "種類が無い（アプリの会話）は今まで通り");
        ok(Caps.learnLine("cap xcli side=ctx diff=0") && Caps.learnLine("cap gcli side=-") && Caps.learnLine("cap curcli side=todo,term diff=1") && Caps.learnLine("cap qwencli diff=0"), "side・diff の表");
        eq("[2, 4]|[2, 4]|true", Arrays.toString(Side.sections(true, "xcli")) + "|" + Arrays.toString(Side.sections(false, "xcli")) + "|" + Side.ctxShown("xcli"),
                "side=ctx diff=0: 変わったファイル・ターミナル・タスクを出さない（ファイル・詳細は残る・ctx のカードは出す）");
        eq("[0, 2, 4]|false", Arrays.toString(Side.sections(true, "gcli")) + "|" + Side.ctxShown("gcli"), "side=-: 変わったファイルは diff の鍵が無いので出る・ターミナル・タスク・コンテキストは出さない");
        eq("[0, 1, 2, 3, 4]|false", Arrays.toString(Side.sections(true, "curcli")) + "|" + Side.ctxShown("curcli"), "side=todo,term: タスクはある・コンテキストは出さない");
        eq("[1, 2, 4]|true", Arrays.toString(Side.sections(false, "qwencli")) + "|" + Side.ctxShown("qwencli"), "side の鍵が無ければ今まで通り（diff=0 だけ効く）");
        eq("[2, 4]", Arrays.toString(Side.sections(false, "xcli")), "タスクが無ければ出さない");

        // 種類ごとの既定と会話ごとの can は厳しい方（Conv.Item.can）・CLI の会話にだけ当てる
        Caps.forget();
        Conv.Item live = live5("al", "claude");
        Conv.Item app = live5("-", "claude");
        eq("ccli", live.kind(), "印 l の claude の会話の種類は ccli");
        eq(null, app.kind(), "アプリの会話は種類の表を当てない");
        // 許可待ちの間だけ付く印 a＋l（Antigravity のアプリの会話・Orca の Codex の会話）は CLI の会話ではない＝can に stop が無ければ種類を引かない
        // （引くと許可待ちの間だけ gcli になり、右のサイドバーの見出しが消えて戻る）
        Conv.Item agyApp = live5("al", "gemini");
        eq("gcli", agyApp.kind(), "can が無い札（古い受け口・まだ来ていない）は今まで通り印だけで決める");
        Can.forget();
        ok(Can.learnLine("can " + L5 + " send,perm"), "アプリの会話の許可待ちの can には stop が無い");
        eq(null, agyApp.kind(), "stop の無い印 l はアプリの会話＝CLI の種類の表を当てない");
        eq(null, live5("al", "codex").kind(), "Orca の Codex の会話の許可待ちも同じ");
        ok(Can.learnLine("can " + L5 + " send,perm,stop"), "受け口が起こした CLI の会話の can には stop がある");
        eq("gcli", agyApp.kind(), "stop があれば CLI の会話（Antigravity CLI）");
        eq("xcli", live5("al", "codex").kind(), "Codex CLI");
        Can.forget();
        for (String w : new String[]{"model", "stop", "files", "topen", "slash", "send", "perm"}) ok(live.can(w) && app.can(w), "表も can も無ければ今のまま " + w);
        ok(Caps.learnLine("cap ccli mdl=none stop=0 files=0 topen=- sl=new"), "ccli は何も許さない既定");
        for (String w : new String[]{"model", "stop", "files", "topen", "slash"}) ok(!live.can(w), "種類ごとの既定が偽なら偽 " + w);
        ok(live.can("send") && live.can("perm"), "send・perm は種類の鍵が無い＝今のまま");
        for (String w : new String[]{"model", "stop", "files", "topen", "slash"}) ok(app.can(w), "アプリの会話は種類の既定に左右されない " + w);
        ok(!Conv.canStop(live, false) && !live.slashAllowed(true, true), "止める・「/」の判断も厳しい方");
        ok(Caps.learnLine("cap ccli mdl=table stop=1 files=1 topen=attach sl=new,conv"), "ccli は全部許す既定");
        for (String w : new String[]{"model", "stop", "files", "topen", "slash"}) ok(live.can(w), "既定が真・can が無ければ真 " + w);
        Can.forget();
        ok(Can.learnLine("can " + L5 + " send"), "can は send だけ");
        for (String w : new String[]{"model", "stop", "files", "topen", "slash"}) ok(!live.can(w), "既定が真でも can が偽なら偽 " + w);
        ok(live.can("send"), "can の send");
        ok(Caps.learnLine("cap ccli stop=0"), "既定が偽に");
        ok(live.can("send") && !live.can("stop"), "send は種類の鍵が無いので can のまま・stop は既定が偽");
        Caps.forget();
        eq(0, Can.size(), "接続が替われば can も忘れる");
    }

    // ---- 表の色のコントラスト（段①）: サーバーの表（cli kinds）の色が地・カードの面の上で 4.5:1 に届かなければ muted

    static boolean readable(int c, int bg, int card) {
        return Tokens.contrast(c, bg) >= 4.5 && Tokens.contrast(c, card) >= 4.5;
    }

    static void contrast() {
        Conv.forgetKinds();
        // サーバーが言う色（Codex・Antigravity の本物と、地に溶ける色と、片方の地でだけ読める色）
        String bad = "cli kinds xcli," + b64("Codex") + ",codex,1E6B47,7FD3A8 gcli," + b64("AG") + ",gemini,2B57B8,9DB8F5 qwencli," + b64("Qwen")
                + ",qwencli,F0F0F0,0A0A0A kimicli," + b64("Kimi") + ",kimicli,5B3CC4,B9A6F5";
        Conv.learnKinds(Conv.cliKinds(bad));
        final int MUT = 0xFF777777, ACCT = 0xFFA8402A;
        int nOk = 0, nMuted = 0;
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int s : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(s, dark, t);
                    int bg = r.colors.bg, card = r.colors.card;
                    String w = t.name + "/" + s + (dark ? "/暗/" : "/明/");
                    for (String src : new String[]{"codex", "gemini", "antigravity", "qwencli", "kimicli"}) {
                        int raw = Conv.srcColor(src, dark, ACCT, MUT);   // 地を言わない呼び方＝確かめない
                        int c = Conv.srcColor(src, dark, ACCT, MUT, bg, card);
                        boolean fine = readable(raw, bg, card);
                        boolean own = src.equals("codex") || src.equals("gemini") || src.equals("antigravity");   // 端末が元から持つ色と同じ値＝確かめない
                        eq(fine || own ? raw : MUT, c, w + src + (fine || own ? "（読める色・端末の色はそのまま）" : "（読めない色は muted）"));
                        if (fine || own) nOk++;
                        else nMuted++;
                    }
                    eq(ACCT, Conv.srcColor("claude", dark, ACCT, MUT, bg, card), w + "claude は組の色（確かめない）");
                    eq(MUT, Conv.srcColor("local", dark, ACCT, MUT, bg, card), w + "知らない係は muted");
                }
            }
        }
        ok(nOk > 0 && nMuted > 0, "試験の色が両方（読める・読めない）を含む（" + nOk + "・" + nMuted + "）");
        // 溶ける色（F0F0F0・0A0A0A）は、UD の明るい・暗い画面で必ず muted になる
        Tokens.Theme ud = Tokens.UD;
        eq(MUT, Conv.srcColor("qwencli", false, ACCT, MUT, ud.light.bg, ud.light.card), "明るい地に白に近い色は muted");
        eq(MUT, Conv.srcColor("qwencli", true, ACCT, MUT, ud.dark.bg, ud.dark.card), "暗い地に黒に近い色は muted");
        eq(0xFFF0F0F0, Conv.srcColor("qwencli", false, ACCT, MUT), "地を言わない呼び方は今まで通り（表の色をそのまま）");
        // 端末が元から持つ色と違う値をサーバーが言えば、Codex の担当でも確かめる（溶ける色は muted）
        Conv.forgetKinds();
        Conv.learnKinds(Conv.cliKinds("cli kinds xcli," + b64("Codex") + ",codex,F0F0F0,0A0A0A"));
        eq(MUT, Conv.srcColor("codex", false, ACCT, MUT, ud.light.bg, ud.light.card), "端末の色と違う値の Codex は確かめる（明）");
        eq(MUT, Conv.srcColor("codex", true, ACCT, MUT, ud.dark.bg, ud.dark.card), "端末の色と違う値の Codex は確かめる（暗）");
        // レトロウィンドウの明るい画面（地 dad6ce）の上の Codex の緑は 4.46:1 だが、端末の色と同じ値なので今まで通り緑のまま
        Conv.forgetKinds();
        Conv.learnKinds(Conv.cliKinds(kindsLine()));
        SkinTable.Roles retro = SkinTable.roles(SkinTable.CLASSIC_RETRO, false, ud);
        ok(Tokens.contrast(0xFF1E6B47, retro.colors.bg) < 4.5, "（前提）レトロ窓の明るい地の上の Codex の緑は 4.5:1 に届かない");
        eq(0xFF1E6B47, Conv.srcColor("codex", false, ACCT, MUT, retro.colors.bg, retro.colors.card), "端末の色と同じ値は確かめない（見た目は今と同じ）");
        // 表が無い時（LEGACY）の色は確かめない（見た目は今と同じ）・知らない担当は muted
        Conv.forgetKinds();
        eq(0xFF1E6B47, Conv.srcColor("codex", false, ACCT, MUT, 0xFF1E6B47, 0xFF1E6B47), "LEGACY の色は地が同じ色でも確かめない");
        eq(MUT, Conv.srcColor("qwencli", false, ACCT, MUT, 0xFFFFFFFF, 0xFFFFFFFF), "表が無い知らない係は muted");
        // サーバーの今の本物の色（cli kinds のまま）: 端末の色と同じ値（Codex・Antigravity）は 4 つのスキン・3 つの組・明暗のどれでも変わらない（見た目は今と同じ）。
        // 新しい ACP の種類は 4.5:1 に届かない地の上だけ muted になる（読めない色を出さない）
        Conv.learnKinds(Conv.cliKinds(kindsLine()));
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int s : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(s, dark, t);
                    String w = t.name + "/" + s + (dark ? "/暗/" : "/明/");
                    for (String src : new String[]{"codex", "gemini", "antigravity"}) {
                        eq(Conv.srcColor(src, dark, ACCT, MUT), Conv.srcColor(src, dark, ACCT, MUT, r.colors.bg, r.colors.card), w + src + ": 端末の色と同じ値は変わらない");
                    }
                    for (String src : new String[]{"curcli", "qwencli", "opencli", "goosecli", "kimicli"}) {
                        int raw = Conv.srcColor(src, dark, ACCT, MUT);
                        eq(readable(raw, r.colors.bg, r.colors.card) ? raw : MUT, Conv.srcColor(src, dark, ACCT, MUT, r.colors.bg, r.colors.card), w + src + ": 読めなければ muted");
                    }
                }
            }
        }
        Conv.forgetKinds();
    }

    // ---- RemoteService の言う順と表を忘れる時機（ソースの読み・Android 側を動かさずに監視する）

    static void order(String root) throws Exception {
        java.io.File f = new java.io.File(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteService.java");
        String src = new String(java.nio.file.Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
        // 1) clicap 1（cliCapSay）→ sessions → cliacp 1（cliAcpSay）の順（clicap は sessions より先・cap の行は cliacp の応えの cli kinds の後ろに付く）
        int cap = src.indexOf("if (!cliCapSay(which, conn)) return;");
        int ses = src.indexOf("out.conv(\"sessions \" + (convOpen", cap);
        int acp = src.indexOf("if (!cliAcpSay(which, conn)) return;", ses);
        ok(cap > 0 && ses > cap && acp > ses, "clicap 1 → sessions → cliacp 1 の順（" + cap + "・" + ses + "・" + acp + "）");
        // sessions は言い終えた接続（早く戻る側）も clicap → cliacp の順
        int e1 = src.indexOf("            cliCapSay(which, conn);");
        int e2 = src.indexOf("            cliAcpSay(which, conn);", e1);
        ok(e1 > 0 && e2 > e1, "言い終えた接続でも clicap → cliacp の順");
        // 2) 表を忘れる所は 2 つ＝パネルを出せなくなった時（言った覚えと一緒に）・新しい接続の言い直し（cliacp の覚えと一緒に）
        eq(2, count(src, "io.github.kobaaiapps.waai.core.Caps.forget();"), "表を忘れる所は 2 つ");
        int off = src.indexOf("cliCapWhich = cliCapConn = -1;");
        ok(off > 0 && src.indexOf("io.github.kobaaiapps.waai.core.Caps.forget();", off) - off < 200, "板を出せなくなったら言った覚えと表を一緒に捨てる");
        int fresh = src.indexOf("cliAcpWhich = cliAcpConn = -1;   // cliacp");
        ok(fresh > 0 && src.indexOf("io.github.kobaaiapps.waai.core.Caps.forget();", fresh) - fresh < 200, "新しい接続の言い直しで、cliacp の覚えと一緒に表を捨てる");
        // 3) 表を覚える口は 1 つ・覚える前に今の道・接続の物かを見る
        eq(1, count(src, "io.github.kobaaiapps.waai.core.Caps.learnLine("), "表を覚える所は 1 つ");
        int learn = src.indexOf("io.github.kobaaiapps.waai.core.Caps.learnLine(");
        int guard = src.lastIndexOf("if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;", learn);
        ok(guard > 0 && learn - guard < 200, "覚える前に、今の道・接続の物かを見る");
        // 4) clidlg 1（cliDlgSay）は clisay 1（cliSaySay）の後・srvq 1 の前・接続ごとに言い直す（言った覚えを捨てる所は clisay と同じ 3 つ）・言い終えた接続の側にも
        int cs = src.indexOf("if (!cliSaySay(which, conn)) return;");
        int cd = src.indexOf("if (!cliDlgSay(which, conn)) return;", cs);
        int sq = src.indexOf("if (!srvqSay(which, conn)) return;", cs);
        ok(cs > 0 && cd > cs && sq > cd, "clisay 1 → clidlg 1 → srvq 1 の順");
        int e3 = src.indexOf("            cliSaySay(which, conn);");
        int e4 = src.indexOf("            cliDlgSay(which, conn);", e3);
        ok(e3 > 0 && e4 > e3, "言い終えた接続でも clisay → clidlg の順");
        eq(3, count(src, "cliSayWhich = cliSayConn = cliDlgWhich = cliDlgConn = -1;"), "clidlg の覚えを捨てる所は clisay と同じ 3 つ（接続し直したら言い直す）");
        eq(0, count(src, "cliSayWhich = cliSayConn = -1;"), "clisay の覚えだけを捨てる所は無い（clidlg の覚えと一緒に捨てる）");
    }

    static int count(String s, String what) {
        int c = 0;
        for (int i = s.indexOf(what); i >= 0; i = s.indexOf(what, i + what.length())) c++;
        return c;
    }

    static class Tcp extends ObjsTest.Tcp {
        boolean cliCap;

        public boolean cliCap() {
            return cliCap;
        }
    }

    /** caps に clicap が無いサーバーへは「clicap 1」を送らない（古いサーバーは知らない行を形の外として接続ごと切る）。 */
    static void gate() {
        Tcp wifi = new Tcp();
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
        eq("clicap 1", Caps.CMD_ON, "言う語");
        ok(!o.canCliCap(), "clicap が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Caps.CMD_ON), "clicap を言わない受け口へは送らない");
        eq(Out.Res.OK, o.conv("cli dirs"), "今の cli の行は通る");
        wifi.cliCap = true;
        ok(o.canCliCap(), "clicap があれば真");
        eq(Out.Res.OK, o.conv(Caps.CMD_ON), "clicap の受け口へは送る");
        eq(Out.Res.DOWN, o.conv("clicap 0"), "1 だけ");
        eq(Out.Res.DOWN, o.conv("clicap 2"), "1 だけ（2）");
        ok(wifi.sent.contains("clicap 1") && !wifi.sent.contains("clicap 0"), "行がそのまま届く");
        wifi.cliLive = false;
        ok(!o.canCliCap(), "clilive が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Caps.CMD_ON), "clilive が無ければ送らない");
        wifi.cliLive = true;
        wifi.convSay = false;
        eq(Out.Res.DOWN, o.conv(Caps.CMD_ON), "convsay が無ければ送らない");
        wifi.convSay = true;
        wifi.conv = false;
        ok(!o.canCliCap(), "conv が無ければ偽");
    }

    /** Link: caps の clicap（clilive が前提・接続ごとに読み直す）と cap の行の受け渡し（caps に clicap の接続だけ・署名つき）。 */
    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 33);
        final String nonce = "301112131415161718191a1b1c1d1e2f";
        final List<String> got = new ArrayList<>();
        Link.Listener ll = new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
            public void cliCap(String body) {
                synchronized (got) {
                    got.add(body);
                }
            }
        };
        Pipe[] cur = {null};
        java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        // 1) clicap を言うサーバー
        Link link = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        NewCoreTest.upPipe(link, cur, fromPhone, key, nonce, "caps clilive cliacp clicap");
        ok(link.cliCapOk(), "caps の clicap を読む");
        java.io.ByteArrayOutputStream w = new java.io.ByteArrayOutputStream();
        w.write(NewCoreTest.signedLine(key, nonce, "cap ccli login=claude usg=claude"));
        w.write(NewCoreTest.signedLine(key, nonce, "cap gcli login=agy usg=agy"));
        cur[0].feed(w.toByteArray());
        waitGot(got, 2);
        synchronized (got) {
            eq(Arrays.asList("cap ccli login=claude usg=claude", "cap gcli login=agy usg=agy"), got, "cap の行を署名を外して渡す");
        }
        link.stop();
        // 2) 古いサーバー（clicap を言わない）: cap の行が来ても使わない
        got.clear();
        Link link2 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link2, cur, fromPhone, key, nonce, "caps clilive cliacp");
        ok(!link2.cliCapOk(), "caps に無い（古い受け口）は false");
        cur[0].feed(NewCoreTest.signedLine(key, nonce, "cap ccli login=claude"));
        Thread.sleep(200);
        synchronized (got) {
            eq("[]", got.toString(), "clicap を言わない接続の cap は使わない");
        }
        link2.stop();
        // 3) clilive が無ければ読まない
        Link link3 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link3, cur, fromPhone, key, nonce, "caps clicap");
        ok(!link3.cliCapOk(), "clilive が無ければ読まない");
        link3.stop();
        // 4) 署名の合わない cap は切る（BADKEY）
        got.clear();
        Link link4 = NewCoreTest.pipeLink(key, cur, fromPhone, ll);
        fromPhone.clear();
        NewCoreTest.upPipe(link4, cur, fromPhone, key, nonce, "caps clilive clicap");
        cur[0].feed("cap ccli login=claude 0000000000000000000000000000000000000000000000000000000000000000\n".getBytes(StandardCharsets.UTF_8));
        NewCoreTest.waitFor(link4, Link.State.BADKEY, "署名の合わない cap は切る");
        synchronized (got) {
            eq("[]", got.toString(), "合わない行は渡さない");
        }
        link4.stop();
    }

    static void waitGot(List<String> got, int want) throws InterruptedException {
        long end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= want) return;
            }
            Thread.sleep(10);
        }
    }
}
