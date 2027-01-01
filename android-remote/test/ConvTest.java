import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Md;
import io.github.kobaaiapps.waai.core.Reply;

/** 会話のパネル（Conv）の読み・並び・畳み・番の見分けの試験（javac と java だけ）。 */
public class ConvTest {
    static int n;
    static final String A = "local_0000000a-0000-4000-8000-00000000000a";
    static final String B = "local_0000000b-0000-4000-8000-00000000000b";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return s.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    /** 見本の表の逃がし（\\ \t \n \r）を戻す。 */
    static String unescape(String s) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c != '\\' || i + 1 >= s.length()) {
                b.append(c);
                continue;
            }
            char n = s.charAt(++i);
            b.append(n == 't' ? '\t' : n == 'n' ? '\n' : n == 'r' ? '\r' : n);
        }
        return b.toString();
    }

    static String marksPath;   // 印の見本の表（args[0]）

    public static void main(String[] a) throws Exception {
        marksPath = a[0];
        sessions();
        lines();
        board();
        more();       // もっと前を読む（cbo・cme・頭へ足す・持つ数・待ち過ぎ）
        moreLink();   // 同: Link の受け渡し（caps に cmore の接続だけ）
        topen();      // サーバー（caps topen）: PC のターミナルで開く（topen・topened）・送れない語 pcterm
        topenLink();  // 同: Link の受け渡し（caps に topen の接続だけ）
        objBoard();   // 物の塊（co）を流れの中に置く・同じ oid は 1 つ
        rows();
        say();
        files();
        cli();
        cliOpts(); // 選択肢の表（cli opts）・選んで始める（cli new2）・badopt
        cliKinds(); // サーバーの表の種類（cli kinds）・知らない種類の名前と色・新しい会話の並び
        diff();    // 差分（G3a）
        fold();    // 長い返事の畳み（G3b）
        System.out.println("ConvTest: " + n + " ok");
    }

    /**
     * 「cli kinds …」の読み（形はサーバーの cli_kinds_line）・覚えた種類の名前・担当・色・
     * cli dirs・cli newed・cli opts・cmt・「/」の鍵が知らない種類も通すこと。覚える前は種類の字・薄い字（今まで通りの知らない担当）。
     */
    static void cliKinds() {
        Conv.forgetKinds();
        String line = "cli kinds ccli," + b64("Claude") + ",claude,B5532A,F6A284 gcli," + b64("Antigravity") + ",gemini,2B57B8,9DB8F5 gemcli,"
                + b64("Gemini") + ",gemcli,1558B0,8AB4F8 qwencli," + b64("Qwen Code") + ",qwencli,5B3CC4,B9A6F5";
        eq("gemcli", Conv.agentName("gemcli"), "覚える前は種類の字");
        eq(0xFF999999, Conv.srcColor("gemcli", false, 0xFF111111, 0xFF999999), "覚える前は薄い字");
        eq("claude", Conv.liveSrc("gemcli"), "覚える前の係は今まで通り");
        // 知らない種類でも cli dirs・cli newed・cli opts は読む（名前は後から来る cli kinds で付く）
        Conv.Dirs d = Conv.cliDirs("cli dirs ccli,xcli,gcli,gemcli,qwencli! " + b64("作業") + "," + b64("C:/w"));
        eq("[ccli, xcli, gcli, gemcli, qwencli]", d.kinds.toString(), "受け口の並びのまま");
        eq("[qwencli]", d.noLogin.toString(), "! も");
        eq(null, Conv.cliDirs("cli dirs ccli,gemini " + b64("作業") + "," + b64("C:/w")), "末尾が cli でない種類は読まない");
        eq("gemcli,local_0000000a-0000-4000-8000-00000000000a,ok", String.join(",", (String) Conv.cliNewed("cli newed gemcli " + A + " ok")[0],
                (String) Conv.cliNewed("cli newed gemcli " + A + " ok")[1], (String) Conv.cliNewed("cli newed gemcli " + A + " ok")[2]), "cli newed");
        ok(Conv.cliOpts(optsLine("qwencli", "{\"models\":[],\"def_model\":null,\"perms\":[\"ask\"]}")) != null, "cli opts");
        eq("cli opts qwencli", Conv.cliOptsAskLine("qwencli"), "表を頼む行");
        eq("new:gemcli", io.github.kobaaiapps.waai.core.Slash.newKey("gemcli"), "新しい会話の「/」の鍵");
        eq("local_0000000a-0000-4000-8000-00000000000a/qwencli", String.join("/", io.github.kobaaiapps.waai.core.Model.cmt("cmt " + A + " qwencli")), "cmt の替え方");
        eq("qwencli", io.github.kobaaiapps.waai.core.Model.howKind("qwencli"), "その種類の cli opts の表");
        // cli kinds を覚えた後
        List<Conv.Kind> ks = Conv.cliKinds(line);
        eq(4, ks.size(), "4 つ");
        eq("ccli,gcli,gemcli,qwencli", ks.get(0).kind + "," + ks.get(1).kind + "," + ks.get(2).kind + "," + ks.get(3).kind, "受け口の並び");
        Conv.learnKinds(ks);
        eq("Gemini|Qwen Code|Antigravity|Claude", Conv.agentName("gemcli") + "|" + Conv.agentName("qwencli") + "|" + Conv.agentName("gcli") + "|" + Conv.agentName("ccli"),
                "名前（今までの種類は今まで通り）");
        eq("gemcli|gemini|claude|codex", Conv.liveSrc("gemcli") + "|" + Conv.liveSrc("gcli") + "|" + Conv.liveSrc("ccli") + "|" + Conv.liveSrc("xcli"), "係");
        eq("Gemini|Qwen Code|Gemini|Claude", Conv.srcName("gemcli") + "|" + Conv.srcName("qwencli") + "|" + Conv.srcName("gemini") + "|" + Conv.srcName("claude"),
                "係の名前（gemini の係は今まで通り）");
        eq("Qwen Code", Conv.cliName("qwencli"), "許可のカードの名前");
        eq(0xFF1558B0, Conv.srcColor("gemcli", false, 0xFF111111, 0xFF999999), "明るい画面の色");
        eq(0xFF8AB4F8, Conv.srcColor("gemcli", true, 0xFF111111, 0xFF999999), "暗い画面の色");
        eq(0xFF2B57B8, Conv.srcColor("gemini", false, 0xFF111111, 0xFF999999), "今までの係の色は今まで通り");
        eq(0xFF111111, Conv.srcColor("claude", false, 0xFF111111, 0xFF999999), "Claude は今まで通り");
        // 形の違う行は読まない（前に覚えた物は残す）
        eq(null, Conv.cliKinds("cli kinds gemcli," + b64("x") + ",gemcli,12345,8AB4F8"), "色の桁");
        eq(null, Conv.cliKinds("cli kinds gemini," + b64("x") + ",gemini,1558B0,8AB4F8"), "種類の形");
        eq(null, Conv.cliKinds("cli kinds gemcli," + b64("a\tb") + ",gemcli,1558B0,8AB4F8"), "制御の字の名前");
        eq(null, Conv.cliKinds("cli kinds gemcli,.,gemcli,1558B0,8AB4F8"), "空の名前");
        eq(null, Conv.cliKinds("cli kinds gemcli," + b64("x") + ",Gem!,1558B0,8AB4F8"), "係の形");
        eq(null, Conv.cliKinds("cli kinds"), "空");
        eq("Gemini", Conv.agentName("gemcli"), "前に覚えた物は残す");
        // 一覧の丸カード（担当）: サーバーの表の担当も並ぶ（知らない担当の後ろ＝名前順）
        java.util.Map<String, Boolean> ag = new java.util.LinkedHashMap<>();
        ag.put("ccli", true);
        ag.put("gemcli", true);
        ag.put("qwencli", false);
        eq("[claude, gemcli]", Conv.chipSrcs(new ArrayList<Conv.Item>(), ag).toString(), "使える種類の係");
        Conv.forgetKinds();
    }

    static String optsLine(String kind, String json) {
        return "cli opts " + kind + " " + Base64.getUrlEncoder().withoutPadding().encodeToString(json.getBytes(StandardCharsets.UTF_8));
    }

    /** cli opts の行の読み・cli opts／cli new2 の行の作り・badopt。行の形は pc-remote の opts_line（JSON は separators=(",",":")・ensure_ascii=False）。 */
    static void cliOpts() {
        String L = "local_6216ad21-84f8-426d-b6ce-4e4f95969ef8";
        // サーバーの opts_line と同じ形（Claude の表）
        String full = "{\"models\":[{\"id\":\"opus\",\"name\":\"Opus 5.5\",\"efforts\":[\"low\",\"medium\",\"high\"],\"def_effort\":null},"
                + "{\"id\":\"sonnet\",\"name\":\"Sonnet 5.5\",\"efforts\":[\"low\",\"high\"],\"def_effort\":\"high\"},"
                + "{\"id\":\"haiku\",\"name\":\"日本語の名前\",\"efforts\":[],\"def_effort\":null}],\"def_model\":\"opus\",\"perms\":[\"ask\",\"plan\"]}";
        Conv.CliOpts t = Conv.cliOpts(optsLine("ccli", full));
        ok(t != null, "表が読める");
        eq("ccli", t.kind, "種類");
        eq(3, t.models.size(), "モデルの数");
        eq("opus|Opus 5.5|[low, medium, high]|null", t.models.get(0).id + "|" + t.models.get(0).name + "|" + t.models.get(0).efforts + "|" + t.models.get(0).defEffort, "1 つ目");
        eq("high", t.models.get(1).defEffort, "既定の強さ");
        eq("日本語の名前", t.models.get(2).name, "日本語の名前（ensure_ascii=False の生の字）");
        eq("opus", t.defModel, "既定のモデル");
        eq("[ask, plan]", t.perms.toString(), "権限");
        eq("[low, medium, high]", t.effortsFor(null).toString(), "モデル null＝既定のモデルの段");
        eq("[low, high]", t.effortsFor("sonnet").toString(), "モデルを指した段");
        eq("[]", t.effortsFor("nothere").toString(), "表に無いモデルの段は空");
        ok(t.allows(null, null, "ask") && t.allows("sonnet", "high", "plan") && t.allows("opus", null, "ask"), "allows: 表の中");
        ok(!t.allows("sonnet", "medium", "ask") && !t.allows("zzz", null, "ask") && !t.allows(null, null, "edit") && !t.allows(null, null, null), "allows: 表の外");
        // 表が空（起動直後のサーバーは models が空で返す）
        Conv.CliOpts e = Conv.cliOpts(optsLine("xcli", "{\"models\":[],\"def_model\":null,\"perms\":[\"ask\"]}"));
        ok(e != null && e.models.isEmpty() && e.defModel == null && e.perms.toString().equals("[ask]"), "空の表");
        ok(e.allows(null, null, "ask") && !e.allows("opus", null, "ask") && !e.allows(null, "low", "ask") && !e.allows(null, null, "plan"), "空の表は既定だけ通る");
        Conv.CliOpts none = Conv.cliOpts(optsLine("gcli", "{\"models\":[],\"def_model\":null,\"perms\":[]}"));
        ok(none != null && none.perms.isEmpty(), "CLI が無い種類（perms が空）");
        // 知らない欄は読み飛ばす（どの深さでも・形は何でも）
        Conv.CliOpts u = Conv.cliOpts(optsLine("ccli", "{\"v\":2,\"extra\":{\"a\":[1,2,{\"b\":null}],\"c\":\"x\\u00e9\"},\"models\":[{\"id\":\"opus\",\"name\":\"O\",\"efforts\":[\"low\"],\"def_effort\":null,"
                + "\"price\":1.5e2,\"tags\":[true,false,null]}],\"def_model\":\"opus\",\"perms\":[\"ask\"],\"later\":true}"));
        ok(u != null && u.models.size() == 1 && u.models.get(0).efforts.toString().equals("[low]") && "opus".equals(u.defModel), "知らない欄を読み飛ばす");
        // 欄が足りない・型が違う
        Conv.CliOpts m0 = Conv.cliOpts(optsLine("ccli", "{}"));
        ok(m0 != null && m0.models.isEmpty() && m0.defModel == null && m0.perms.isEmpty(), "欄が無い＝空の表");
        Conv.CliOpts ty = Conv.cliOpts(optsLine("ccli", "{\"models\":\"x\",\"def_model\":5,\"perms\":{\"a\":1}}"));
        ok(ty != null && ty.models.isEmpty() && ty.defModel == null && ty.perms.isEmpty(), "型が違う欄は無いのと同じ");
        // 値の照らし直し: 形の外のモデル・段・権限は捨てる（行は捨てない）
        Conv.CliOpts s = Conv.cliOpts(optsLine("ccli", "{\"models\":[{\"id\":\"-x\",\"name\":\"a\",\"efforts\":[]},{\"id\":\"Opus\",\"name\":\"b\",\"efforts\":[]},"
                + "{\"id\":\"ok1\",\"name\":\"c\",\"efforts\":[\"--x\",\"HIGH\",\"low\",\"low\",\"\",7,\"a b\"],\"def_effort\":\"HIGH\"},{\"id\":\"ok1\",\"name\":\"dup\",\"efforts\":[]},"
                + "{\"id\":\"" + new String(new char[49]).replace('\0', 'a') + "\",\"name\":\"long\"},{\"name\":\"noid\"},3,\"s\"],"
                + "\"def_model\":\"gone\",\"perms\":[\"ask\",\"yolo\",\"plan\",\"ask\",1]}"));
        eq("[ok1]", ids(s).toString(), "形の外・重なり・id 無しのモデルは捨てる");
        eq("[low]", s.models.get(0).efforts.toString(), "形の外の段・重なりは捨てる");
        eq(null, s.models.get(0).defEffort, "既定の強さが段に無い（形の外）→ null");
        eq(null, s.defModel, "既定のモデルが表に無い → null");
        eq("[ask, plan]", s.perms.toString(), "知らない権限・重なりは捨てる（yolo は電話へ出さない）");
        // 数の上限（16 モデル・8 段）
        StringBuilder many = new StringBuilder("{\"models\":[");
        for (int i = 0; i < 20; i++) many.append(i > 0 ? "," : "").append("{\"id\":\"m").append(i).append("\",\"name\":\"n\",\"efforts\":[\"e1\",\"e2\",\"e3\",\"e4\",\"e5\",\"e6\",\"e7\",\"e8\",\"e9\",\"e10\"]}");
        Conv.CliOpts mx = Conv.cliOpts(optsLine("ccli", many.append("],\"def_model\":\"m3\",\"perms\":[\"ask\"]}").toString()));
        eq(16, mx.models.size(), "モデルは 16 まで");
        eq(8, mx.models.get(0).efforts.size(), "段は 8 まで");
        eq("m3", mx.defModel, "既定のモデル");
        // 表示名: 40 字・制御の字・向きを変える字・幅の無い字を消す・空白は 1 つに・空なら id
        StringBuilder aaa = new StringBuilder();
        for (int i = 0; i < 60; i++) aaa.append('あ');
        Conv.CliOpts nm = Conv.cliOpts(optsLine("ccli", "{\"models\":[{\"id\":\"a1\",\"name\":\"  A\\u202eB\\u200bC\\u0007\\n  D\\u3000E \"},{\"id\":\"a2\",\"name\":\"" + aaa + "\"},"
                + "{\"id\":\"a3\",\"name\":\"\\u200b\"},{\"id\":\"a4\"},{\"id\":\"a5\",\"name\":7}],\"def_model\":\"a1\",\"perms\":[\"ask\"]}"));
        eq("ABC D E", nm.models.get(0).name, "制御・向き・幅の無い字を消し、空白を 1 つに");
        eq(40, nm.models.get(1).name.length(), "40 字まで");
        eq("a3|a4|a5", nm.models.get(2).name + "|" + nm.models.get(3).name + "|" + nm.models.get(4).name, "空・無い・型違いの名前は id");
        // surrogate pair の名前（\ud83d\ude00＝絵文字）は字として数える
        Conv.CliOpts em = Conv.cliOpts(optsLine("ccli", "{\"models\":[{\"id\":\"e1\",\"name\":\"\\ud83d\\ude00x\"}]}"));
        eq("\uD83D\uDE00x", em.models.get(0).name, "対の字は 1 字として残る");
        // 形の違う行は null
        eq(null, Conv.cliOpts("cli opts ccli"), "頼みの行は表ではない");
        eq(null, Conv.cliOpts("cli opts ccli a b"), "欄が多い");
        eq(null, Conv.cliOpts("cli opts bogus " + optsLine("ccli", "{}").substring(14)), "知らない種類");
        eq(null, Conv.cliOpts("cli opts claude " + optsLine("ccli", "{}").substring(14)), "1.52 の種類");
        eq(null, Conv.cliOpts("cli dirs ccli " + optsLine("ccli", "{}").substring(14)), "別の行");
        eq(null, Conv.cliOpts(null), "null");
        eq(null, Conv.cliOpts("cli opts ccli !!!"), "base64 の外の字");
        eq(null, Conv.cliOpts("cli opts ccli ."), "空の印（.）は表ではない");
        eq(null, Conv.cliOpts("cli opts ccli A"), "base64 として崩れ（1 字）");
        eq(null, Conv.cliOpts(optsLine("ccli", "")), "空の JSON");
        eq(null, Conv.cliOpts(optsLine("ccli", "{")), "JSON が途中で切れた");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"models\":[}")), "JSON の崩れ");
        eq(null, Conv.cliOpts(optsLine("ccli", "[]")), "最上位が object でない");
        eq(null, Conv.cliOpts(optsLine("ccli", "\"x\"")), "最上位が文字列");
        eq(null, Conv.cliOpts(optsLine("ccli", "{} x")), "後ろに余り");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"a\":1,}")), "末尾のカンマ");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"a\":\"\\x\"}")), "知らないエスケープ");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"a\":\"\\u12G4\"}")), "\\u の崩れ");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"a\":nul}")), "null の綴り違い");
        eq(null, Conv.cliOpts(optsLine("ccli", "{\"a\":\"x\ny\"}")), "文字列の中の生の改行");
        eq(null, Conv.cliOpts(optsLine("ccli", "[[[[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]]]]")), "深すぎる入れ子");
        StringBuilder deep = new StringBuilder("{\"x\":");
        for (int i = 0; i < 5000; i++) deep.append('[');
        eq(null, Conv.cliOpts(optsLine("ccli", deep.toString())), "とても深い入れ子でも落ちない");
        StringBuilder huge = new StringBuilder("{\"x\":\"");
        for (int i = 0; i < Conv.OPTS_B64_MAX; i++) huge.append('a');
        eq(null, Conv.cliOpts(optsLine("ccli", huge.append("\"}").toString())), "行が長すぎる");
        // スマホの行
        eq("cli opts ccli", Conv.cliOptsAskLine("ccli"), "表を頼む行");
        eq("cli opts gcli", Conv.cliOptsAskLine("gcli"), "gcli");
        eq(null, Conv.cliOptsAskLine("claude"), "1.52 の種類は頼まない");
        eq(null, Conv.cliOptsAskLine(null), "種類 null");
        String dir = b64("C:/w"), tx = b64("はじめ");
        eq("cli new2 ccli " + dir + " opus high plan " + tx, Conv.cliNew2Line("ccli", "C:/w", "opus", "high", "plan", "はじめ"), "選んで始める行");
        eq("cli new2 xcli " + dir + " - - ask " + tx, Conv.cliNew2Line("xcli", "C:/w", null, null, "ask", "はじめ"), "既定は - ");
        eq("cli new2 gcli " + dir + " m1 - ask " + tx, Conv.cliNew2Line("gcli", "C:/w", "m1", null, "ask", "はじめ"), "モデルだけ");
        eq("cli new2 ccli " + dir + " - low ask " + tx, Conv.cliNew2Line("ccli", "C:/w", null, "low", "ask", "はじめ"), "強さだけ");
        eq("cli new2 ccli " + dir + " gpt-5.1[x] - ask " + tx, Conv.cliNew2Line("ccli", "C:/w", "gpt-5.1[x]", null, "ask", "はじめ"), "id に使える字（. [ ] -）");
        eq(null, Conv.cliNew2Line("claude", "C:/w", null, null, "ask", "x"), "1.52 の種類");
        eq(null, Conv.cliNew2Line("ccli", null, null, null, "ask", "x"), "作業フォルダを選んでいない");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, null, "ask", ""), "空は送らない");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, null, "ask", null), "文 null");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, null, "ask", "a\u0001b"), "制御の字");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, null, null, "x"), "権限が無い");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, null, "yolo", "x"), "知らない権限（編集を許す・全部許す系は出さない）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", "-x", null, "ask", "x"), "モデルの形（頭が - ）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", "Opus", null, "ask", "x"), "モデルの形（大文字）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", "a b", null, "ask", "x"), "モデルの形（空白）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", "", null, "ask", "x"), "モデルの形（空）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, "HIGH", "ask", "x"), "強さの形（大文字）");
        eq(null, Conv.cliNew2Line("ccli", "C:/w", null, "-", "ask", "x"), "強さの形（- は null で言う）");
        eq(8, Conv.cliNew2Line("ccli", "C:/w", "opus", "low", "ask", "x").split(" ").length, "行は 7 つの欄");
        eq(null, Conv.cliNew2Line("ccli", new String(new char[401]).replace('\0', 'd'), null, null, "ask", "x"), "作業フォルダが長すぎる");
        // badopt: cli newed の語（形は今のまま・訳の字が増えた）
        Object[] bo = Conv.cliNewed("cli newed ccli - badopt");
        eq("ccli,null,badopt", bo[0] + "," + bo[1] + "," + bo[2], "badopt の答え");
        eq(null, Conv.cliNewed("cli newed ccli " + L + " badopt"), "badopt に番号は付かない");
        ok(Conv.anewNote("badopt", "ccli").contains("選び直"), "badopt の訳の字");
        ok(!Conv.anewNote("badopt", "ccli").contains("始められませんでした"), "badopt は「知らない語」の形で出さない");
        ok(Conv.optValueOk("opus") && Conv.optValueOk("a.b_c[1]-") && !Conv.optValueOk("-a") && !Conv.optValueOk("A") && !Conv.optValueOk(null) && !Conv.optValueOk(""), "値の形");
        ok(Conv.optPermOk("ask") && Conv.optPermOk("plan") && !Conv.optPermOk("edit") && !Conv.optPermOk(null), "権限の形");
    }

    static List<String> ids(Conv.CliOpts t) {
        List<String> l = new ArrayList<>();
        for (Conv.OptModel m : t.models) l.add(m.id);
        return l;
    }

    /** Edit・Write の差分は道具の説明の後ろに改行で続く（古い形はそのまま読める）。 */
    static void diff() {
        Conv.Block e = blk(1, 1, 't', "Edit\tapp.py\n a\n-b\n+B\n⋯\n+d");
        eq("Edit", e.toolName(), "名前");
        eq("app.py", e.toolDesc(), "説明は最初の改行まで");
        eq(java.util.Arrays.asList(" a", "-b", "+B", "⋯", "+d"), e.diff(), "差分の行");
        eq("Edit: app.py", Conv.toolLine(e), "1行の字に差分は入らない");
        Conv.Block o = blk(1, 2, 't', "Edit\tapp.py");
        eq(0, o.diff().size(), "古い受け口の形＝差分なし");
        eq("app.py", o.toolDesc(), "古い形の説明");
        eq("Bash", blk(1, 3, 't', "Bash").toolName(), "タブも無い形");
        eq(0, blk(1, 3, 't', "Bash").diff().size(), "タブも無い形に差分なし");
        List<Conv.Block> l = new ArrayList<>();
        l.add(e);
        l.add(blk(1, 4, 't', "Write\tb.py\n+x"));
        eq("ツール 2 件（Edit・Write）", Conv.toolsLabel(l), "束の字");
    }

    /** 長い返事の畳み。短ければ畳まない・表・コードは行で切る・長い 1 段落は字で切る・隠した字の数。 */
    static void fold() {
        eq(null, Md.fold(Md.parse("短い文です。\n\n- 箇条"), 14, 24), "短い返事は畳まない");
        StringBuilder t = new StringBuilder("| 項目 | 値 |\n|---|---|\n");
        for (int i = 0; i < 40; i++) t.append("| 名前").append(i).append(" | 値").append(i).append(" |\n");
        Md.Fold f = Md.fold(Md.parse("先に説明です。\n\n" + t), 14, 24);
        ok(f != null, "長い表は畳む");
        eq(Md.P, f.head.get(0).type, "頭の説明は残る");
        int rows = 0;
        for (Md.Block b : f.head) if (b.type == Md.ROW) rows += b.pairs.size();
        ok(rows > 0 && rows <= 14, "表は頭の数行だけ（" + rows + "）");
        ok(f.hiddenChars > 100, "隠した字の数");
        StringBuilder c = new StringBuilder("```\n");
        for (int i = 0; i < 60; i++) c.append("line ").append(i).append('\n');
        f = Md.fold(Md.parse("見て\n\n" + c + "```\n"), 14, 24);
        ok(f != null, "長いコードは畳む");
        Md.Block code = f.head.get(f.head.size() - 1);
        eq(Md.CODE, code.type, "コードの枠は残る");
        ok(code.text.endsWith("…") && code.text.split("\n").length <= 14, "コードは行で切って … を付ける");
        StringBuilder p = new StringBuilder();
        for (int i = 0; i < 400; i++) p.append("長い段落");
        f = Md.fold(Md.parse(p.toString()), 14, 24);
        ok(f != null && f.head.size() == 1, "1 段落だけでも長ければ畳む");
        ok(f.head.get(0).text.length() <= 14 * 20 + 1 && f.head.get(0).text.endsWith("…"), "字で切る");
        ok(f.hiddenChars >= 1600 - 14 * 20 - 1 && f.hiddenChars <= 1600 - 14 * 20 + 1, "隠した字の数は残り（" + f.hiddenChars + "）");
        StringBuilder many = new StringBuilder();
        for (int i = 0; i < 30; i++) many.append("段落").append(i).append("です。\n\n");
        f = Md.fold(Md.parse(many.toString()), 14, 24);
        ok(f != null && f.head.size() == 14 && f.head.get(13).text.startsWith("段落13"), "段落が続く物は塊ごと 14 行分");
        eq(null, Md.fold(new ArrayList<Md.Block>(), 14, 24), "空");
    }

    /** CLI の会話の行（サーバーの cli_dirs_line・_cli・_cli_view と同じ形）。 */
    static void cli() throws Exception {
        String L = "local_6216ad21-84f8-426d-b6ce-4e4f95969ef8";
        // 一覧の印 l（sessions 7）＝live・印 a が無ければ live にしない
        List<Conv.Item> it = Conv.sessions("sessions " + L + "," + b64("Claude CLI・作業：x") + ",5,ral,-,claude "
                + "local_0000000a-0000-4000-8000-00000000000a," + b64("A") + ",5,rl,-,claude");
        eq(true, it.get(0).live && it.get(0).agent, "印 a と l＝CLI の会話");
        eq(false, it.get(1).live, "印 a が無ければ CLI の会話にしない");
        eq(null, Conv.sessions("sessions " + L + "," + b64("x") + ",5,lr,-,claude"), "印の並びが違う");
        // 作業フォルダの候補
        Conv.Dirs d = Conv.cliDirs("cli dirs ccli,xcli " + b64("作業") + "," + b64("C:\\Users\\x\\作業") + " " + b64("home") + "," + b64("C:/Users/x"));
        eq("[ccli, xcli]", d.kinds.toString(), "種類");
        eq("作業|C:\\Users\\x\\作業", d.dirs.get(0)[0] + "|" + d.dirs.get(0)[1], "名前と道");
        eq(0, Conv.cliDirs("cli dirs - -").dirs.size(), "無い");
        eq(null, Conv.cliDirs("cli dirs bogus -"), "知らない種類");
        eq(null, Conv.cliDirs("cli dirs ccli " + b64("x")), "道が無い");
        // 始めた訳・did・perm・draft
        Object[] nw = Conv.cliNewed("cli newed ccli " + L + " ok");
        eq("ccli," + L + ",ok", nw[0] + "," + nw[1] + "," + nw[2], "始めた");
        Object[] ng = Conv.cliNewed("cli newed xcli - nodir");
        eq("xcli,null,nodir", ng[0] + "," + ng[1] + "," + ng[2], "始められない");
        eq(null, Conv.cliNewed("cli newed ccli - ok"), "ok なのに番号が無い");
        eq(null, Conv.cliNewed("cli newed claude " + L + " ok"), "1.52 の種類は来ない");
        eq(L + ",stop,idle", String.join(",", Conv.cliDid("cli did " + L + " stop idle")), "止めた訳");
        eq(null, Conv.cliDid("cli did " + L + " run ok"), "知らない頼み");
        String[] pm = Conv.cliPerm("cli perm " + L + " p3 " + b64("Bash\techo hi"));
        eq(L + ",p3,Bash\techo hi", String.join(",", pm), "許可の問い");
        eq("Bash|echo hi", String.join("|", Conv.permParts(pm[2])), "道具と中身");
        String[] none = Conv.cliPerm("cli perm " + L + " - .");
        eq(L + ",null,", none[0] + "," + none[1] + "," + none[2], "問いが無い");
        eq(null, Conv.cliPerm("cli perm " + L + " - " + b64("x")), "番が無いのに字がある");
        eq(null, Conv.cliPerm("cli perm " + L + " q3 " + b64("x")), "番の形");
        eq(L + ",考えて", String.join(",", Conv.cliDraft("cli draft " + L + " " + b64("考えて"))), "書きかけ");
        eq(L + ",", String.join(",", Conv.cliDraft("cli draft " + L + " .")), "書きかけが無い");
        // スマホの行
        eq("cli new ccli " + b64("C:/w") + " " + b64("はじめ"), Conv.cliNewLine("ccli", "C:/w", "はじめ"), "始める行");
        eq(null, Conv.cliNewLine("ccli", null, "x"), "作業フォルダを選んでいない");
        eq(null, Conv.cliNewLine("ccli", "C:/w", ""), "空は送らない");
        eq(null, Conv.cliNewLine("claude", "C:/w", "x"), "1.52 の種類");
        eq(null, Conv.cliNewLine("ccli", "C:/w", "a\u0001b"), "制御の字");
        eq("cli perm " + L + " p3 y", Conv.cliPermLine(L, "p3", true), "許す");
        eq("cli perm " + L + " p3 n", Conv.cliPermLine(L, "p3", false), "断る");
        eq(null, Conv.cliPermLine(L, "3", true), "番の形");
        // 選べる選び肢の種類（cli permk）とボタンの並び・選んだ種類で答える
        eq(L + ",p3,allow_once,allow_always,reject_once", String.join(",", Conv.cliPermKinds("cli permk " + L + " p3 reject_once,allow_always,allow_once")),
                "種類は決まった並びに");
        eq(L + ",p3,allow_once", String.join(",", Conv.cliPermKinds("cli permk " + L + " p3 allow_once,allow_sometimes")), "知らない種類は読み捨てる");
        eq(null, Conv.cliPermKinds("cli permk " + L + " q3 allow_once"), "番の形");
        eq(null, Conv.cliPermKinds("cli permk " + L + " p3"), "種類が無い");
        eq(null, Conv.cliPerm("cli permk " + L + " p3 allow_once"), "permk は問いの行ではない");
        eq("[[n, y]]", Conv.permRows(null).toString(), "permk が来ていない＝今まで通り 断る・許す");
        eq("[[n, y]]", Conv.permRows(java.util.Arrays.asList("allow_once", "reject_once")).toString(), "「いつも」が無い＝今まで通り 2 つ");
        eq("[[reject_once, allow_once], [reject_always, allow_always]]",
                Conv.permRows(java.util.Arrays.asList("allow_once", "allow_always", "reject_once", "reject_always")).toString(), "4 つ");
        eq("[[reject_once, allow_once], [allow_always]]",
                Conv.permRows(java.util.Arrays.asList("allow_once", "allow_always", "reject_once")).toString(), "出ている物だけ");
        eq("[[n], [allow_always]]", Conv.permRows(java.util.Arrays.asList("allow_always")).toString(), "拒否が 1 つも無い＝断るを足す");
        eq("[[n, allow_once], [reject_always, allow_always]]",
                Conv.permRows(java.util.Arrays.asList("allow_once", "allow_always", "reject_always")).toString(),
                "1.89.14: 今回だけ拒否が無ければ、いつも拒否があっても今回だけ断る n を出す");
        ok(Conv.alwaysNote("reject_always").contains("断られる") && Conv.alwaysNote("allow_always").contains("聞かずに動く"), "いつも拒否・いつも許可の 1 回目の一言");
        eq("許可|拒否|今回だけ許可|いつも許可|今回だけ拒否|いつも拒否", Conv.permLabel("y") + "|" + Conv.permLabel("n") + "|" + Conv.permLabel("allow_once")
                + "|" + Conv.permLabel("allow_always") + "|" + Conv.permLabel("reject_once") + "|" + Conv.permLabel("reject_always"), "ボタンの字");
        // Claude の裏の会話の許可のフックの問い＝今回だけ拒否・今回だけ許可・この会話の間は許可・断る一言の印 note
        eq(L + ",p897116693,allow_once,allow_session,reject_once,note",
                String.join(",", Conv.cliPermKinds("cli permk " + L + " p897116693 note,allow_once,allow_session,reject_once")), "allow_session と note を読む（note は最後）");
        eq("[[reject_once, allow_once], [allow_session]]",
                Conv.permRows(java.util.Arrays.asList("allow_once", "allow_session", "reject_once", "note")).toString(), "この会話の間は許可は 2 行目・note はボタンにしない");
        eq(null, Conv.cliPermLine(L, "p3", "note"), "note は答えの種類ではない");
        // 拒否の一言の欄: note がある問いの今回だけの拒否だけ開く
        java.util.List<String> hk = java.util.Arrays.asList("allow_once", "allow_session", "reject_once", "note");
        ok(Conv.permNoteOpens(hk, "reject_once") && Conv.permNoteOpens(hk, "n"), "note のある問いの拒否は一言の欄を開く");
        ok(!Conv.permNoteOpens(hk, "allow_once") && !Conv.permNoteOpens(hk, "reject_always"), "許可・いつも拒否は開かない");
        ok(!Conv.permNoteOpens(java.util.Arrays.asList("allow_once", "reject_once"), "reject_once") && !Conv.permNoteOpens(null, "n"), "note の無い問いは今まで通りすぐ拒否");
        // 押したカードの問いの番が今の問いと違えば答えない
        ok(Conv.permSame(L, "p3", L, new String[]{"p3", "x"}), "同じ問いへは答える");
        ok(!Conv.permSame(L, "p3", L, new String[]{"p4", "x"}), "次の問いに替わっていたら答えない");
        ok(!Conv.permSame(L, "p3", "local_00000000-0000-4000-8000-000000000001", new String[]{"p3", "x"}), "別の会話");
        ok(!Conv.permSame(L, "p3", L, null) && !Conv.permSame(null, "p3", L, new String[]{"p3", "x"}), "問いが無い");
        // caps permmark: 印の見本の表（サーバー・PC 版と同じファイル＝pc-remote/testdata/perm_mark_table.tsv）
        List<String[]> marks = new ArrayList<>();
        for (String line : java.nio.file.Files.readAllLines(java.nio.file.Paths.get(marksPath), java.nio.charset.StandardCharsets.UTF_8)) {
            if (line.isEmpty() || line.startsWith("#")) continue;
            int tab = line.indexOf('\t');
            marks.add(new String[]{unescape(line.substring(tab + 1)), line.substring(0, tab)});
        }
        ok(marks.size() >= 10, "印の見本の表を読めた: " + marks.size());
        for (String[] m : marks) eq("cli perm " + L + " p3 y m:" + m[1], Conv.permMarked(Conv.cliPermLine(L, "p3", "y"), m[0]), "印 " + m[1]);
        eq("cli perm " + L + " p3 reject_once 6aaa m:7fa1990a20bbb67d", Conv.permMarked("cli perm " + L + " p3 reject_once 6aaa", "Bash\tgit push origin main"), "一言の後ろ");
        eq(null, Conv.permMarked(null, "Bash\tls"), "作れない行には付けない");
        eq("内容が変わりました。もう一度確かめてください", Conv.cliDidNote("perm", "changed"), "印が違って答えなかった");
        eq("cli perm " + L + " p3 reject_once " + java.util.Base64.getUrlEncoder().withoutPadding().encodeToString("別の 名前で".getBytes(java.nio.charset.StandardCharsets.UTF_8)),
                Conv.cliPermNoteLine(L, "p3", "reject_once", "  別の\n名前で\u0007 "), "一言は 1 行に・制御の字を除く");
        ok(Conv.cliPermNoteLine(L, "p3", "n", "理由").startsWith("cli perm " + L + " p3 reject_once "), "n でも一言つきは reject_once");
        eq("cli perm " + L + " p3 n", Conv.cliPermNoteLine(L, "p3", "n", "   "), "空の一言は付けない（一言なしの拒否）");
        eq(null, Conv.cliPermNoteLine(L, "p3", "allow_once", "理由"), "許すには一言を付けない");
        eq(Conv.PERM_NOTE_MAX, Conv.permNoteClean(new String(new char[300]).replace('\0', 'あ')).length(), "200 字で切る");
        eq(199, Conv.permNoteClean(new String(new char[199]).replace('\0', 'あ') + "😀").length(), "サロゲートの片割れを残さない");
        eq("この会話の間は許可", Conv.permLabel("allow_session"), "ボタンの字");
        eq("cli perm " + L + " p3 allow_session", Conv.cliPermLine(L, "p3", "allow_session"), "この会話の間は許可で答える");
        ok(Conv.permAllows("allow_session"), "許す側（止めるスイッチの間は押せない色）");
        eq("cli perm " + L + " p3 allow_always", Conv.cliPermLine(L, "p3", "allow_always"), "いつも許可");
        eq("cli perm " + L + " p3 reject_once", Conv.cliPermLine(L, "p3", "reject_once"), "今回だけ拒否");
        eq("cli perm " + L + " p3 y", Conv.cliPermLine(L, "p3", "y"), "y は今まで通り");
        eq(null, Conv.cliPermLine(L, "p3", "allow"), "知らない語");
        eq(true, Conv.permAllows("allow_always") && Conv.permAllows("y") && !Conv.permAllows("reject_once") && !Conv.permAllows("n"), "許す側");
        eq("この問いにはその選択肢がないので、答えていません", Conv.cliDidNote("perm", "nokind"), "受け口の nokind");
        for (String w : new String[]{"unsupported", "busy"}) ok(!Conv.cliDidNote("perm", w).contains(w), "押せない訳に内輪の語を出さない " + w);
        ok(Conv.cliDidNote("perm", "dry").contains("PC の画面で答えてください") && !Conv.cliDidNote("perm", "dry").contains("dry"), "押さない設定の間は内輪の語を出さない");
        eq("cli stop " + L, Conv.cliStopLine(L), "止める");
        eq("Claude", Conv.agentName("ccli"), "名前（1.86: 画面に CLI を付けない）");
        eq("Codex", Conv.agentName("xcli"), "名前");
        eq(true, Conv.isLive("xcli") && !Conv.isLive("codex"), "種類");
        // Antigravity CLI（gcli・担当は gemini＝青）
        eq("[ccli, xcli, gcli]", Conv.cliDirs("cli dirs ccli,xcli,gcli " + b64("作業") + "," + b64("C:/w")).kinds.toString(), "1.72: gcli");
        Object[] gn = Conv.cliNewed("cli newed gcli - none");
        eq("gcli,null,none", gn[0] + "," + gn[1] + "," + gn[2], "1.72: gcli の訳");
        eq("cli new gcli " + b64("C:/w") + " " + b64("はじめ"), Conv.cliNewLine("gcli", "C:/w", "はじめ"), "1.72: gcli を始める行");
        eq("Antigravity", Conv.agentName("gcli"), "1.72: 名前");
        eq("gemini|codex|claude", Conv.liveSrc("gcli") + "|" + Conv.liveSrc("xcli") + "|" + Conv.liveSrc("ccli"), "1.72: 係");
        // ログインしていない CLI（種類の後ろの !・agents の値 2）
        Conv.Dirs dl = Conv.cliDirs("cli dirs ccli!,xcli,gcli! " + b64("作業") + "," + b64("C:/w"));
        eq("[ccli, xcli, gcli]", dl.kinds.toString(), "1.74.13: ! の付いた種類も入っている CLI");
        eq("[ccli, gcli]", dl.noLogin.toString(), "1.74.13: ログインしていない種類");
        eq(0, Conv.cliDirs("cli dirs ccli,xcli " + b64("作業") + "," + b64("C:/w")).noLogin.size(), "1.74.13: 今までの行はログイン扱い");
        eq(null, Conv.cliDirs("cli dirs ccli!! " + b64("作業") + "," + b64("C:/w")), "1.74.13: ! は 1 つだけ");
        eq(null, Conv.cliDirs("cli dirs bogus! " + b64("作業") + "," + b64("C:/w")), "1.74.13: 知らない種類");
        // ログイン切れ CLI（~）と expiredTapNote
        Conv.Dirs de = Conv.cliDirs("cli dirs ccli!,xcli~,gcli~ " + b64("作業") + "," + b64("C:/w"));
        eq("[ccli, xcli, gcli]", de.kinds.toString(), "1.79: ~ も入っている CLI");
        eq("[ccli]", de.noLogin.toString(), "1.79: ! は noLogin");
        eq("[xcli, gcli]", de.expired.toString(), "1.79: ~ は expired");
        eq(null, Conv.cliDirs("cli dirs ccli~~ " + b64("作業") + "," + b64("C:/w")), "1.79: ~ は 1 つだけ");
        eq(null, Conv.cliDirs("cli dirs ccli!~ " + b64("作業") + "," + b64("C:/w")), "1.79: !~ の併用は不可");
        eq("Claude はログイン切れです。このまま試せます（失敗時は PC で再ログインしてください）", Conv.expiredTapNote("ccli"), "1.79: ~ タップ時の案内");
        eq("Claude はログイン切れです。このまま試せます（失敗時は PC で再ログインしてください）", Conv.expiredTapNote("claude"), "1.79: （裏）を外した案内");
        eq("PC で Claude にログインし直してください", Conv.loginNote("ccli"), "1.74.13: 灰色の釦を押した一言");
        eq("PC で Codex にログインし直してください", Conv.loginNote("codex"), "1.74.13: 名前");
        eq("PC で Claude にログインし直してください", Conv.loginNote("claude"), "1.74.13: 括弧（裏）を外した名前で言う");
        eq("PC で Claude にログインし直してください（長押しで始められます）", Conv.loginTapNote("claude"), "1.74.13: 逃げ道の一言");
        // 一覧の描き直しの印＝ログインしていない種類が変われば変わる（順に依らない）
        java.util.Set<String> n1 = new java.util.HashSet<>(java.util.Arrays.asList("xcli", "ccli"));
        java.util.Set<String> n2 = new java.util.LinkedHashSet<>(java.util.Arrays.asList("ccli", "xcli"));
        eq(Conv.noLoginSig(n1), Conv.noLoginSig(n2), "1.74.13: 同じ集まりは同じ印（順に依らない）");
        ok(!Conv.noLoginSig(n1).equals(Conv.noLoginSig(new java.util.HashSet<String>())), "1.74.13: ログアウトで変わる");
        ok(!Conv.noLoginSig(n1).equals(Conv.noLoginSig(new java.util.HashSet<>(java.util.Arrays.asList("xcli")))), "1.74.13: ログインし直しで変わる");
        eq("", Conv.noLoginSig(null), "1.74.13: 無ければ空");
        // authSig
        java.util.Set<String> ex1 = new java.util.HashSet<>(java.util.Arrays.asList("gcli", "xcli"));
        java.util.Set<String> ex2 = new java.util.LinkedHashSet<>(java.util.Arrays.asList("xcli", "gcli"));
        eq(Conv.authSig(n1, ex1), Conv.authSig(n2, ex2), "1.79: authSig は順に依らない");
        ok(!Conv.authSig(n1, ex1).equals(Conv.authSig(n1, null)), "1.79: expired の有無で authSig が変わる");
        eq(Conv.noLoginSig(n1), Conv.authSig(n1, new java.util.HashSet<String>()), "1.79: expired 空なら noLoginSig と同じ");
        eq("Antigravity|Codex|Claude", Conv.cliName("gemini") + "|" + Conv.cliName("codex") + "|" + Conv.cliName("claude"),
                "1.72: 許可の問いの CLI の名前");
        List<Conv.Item> g = Conv.sessions("sessions " + L + "," + b64("Antigravity CLI・作業：x") + ",5,ral,-,gemini");
        eq(true, g.get(0).live && "gemini".equals(g.get(0).src), "1.72: 一覧の係 gemini の CLI の会話");
        eq(true, Conv.anewNote("none", "gcli").startsWith("Antigravity はこの PC で使えません"), "1.72: 訳");
        eq(true, Conv.cliDidNote("perm", "noonce").contains("許可していません"), "1.72: 今回だけ許可の選び肢が無い");
        eq("止めた後なので許可していません", Conv.cliDidNote("perm", "idle"), "1.72: 止めた後の許可");
        eq("止めるものがありません（答え終わっています）", Conv.cliDidNote("stop", "idle"), "止める物が無い");
        eq("止めました", Conv.cliDidNote("stop", "ok"), "訳");
        eq(true, Conv.anewNote("nodir", "ccli").contains("作業フォルダ"), "訳");
    }

    /** 会話へ送るファイルの行（サーバーの check_args・Inbox と同じ決まり）。 */
    static void files() {
        eq("fput 3 100 " + b64("a.jpg"), io.github.kobaaiapps.waai.core.Files.putLine(3, 100, "a.jpg"), "始め");
        eq(null, io.github.kobaaiapps.waai.core.Files.putLine(3, 0, "a"), "空は送らない");
        eq(null, io.github.kobaaiapps.waai.core.Files.putLine(3, io.github.kobaaiapps.waai.core.Files.MAX + 1, "a"), "大きすぎる");
        byte[] d = new byte[10000];
        for (int i = 0; i < d.length; i++) d[i] = (byte) (i * 7);
        String l0 = io.github.kobaaiapps.waai.core.Files.datLine(3, d, 0);
        eq(true, l0.startsWith("fdat 3 0 "), "中身の行");
        eq(6000, l0.length() - "fdat 3 0 ".length(), "1 行の base64 は 6000 字（受け口の FILE_CHUNK）");
        String l2 = io.github.kobaaiapps.waai.core.Files.datLine(3, d, 9000);
        eq(1000, java.util.Base64.getUrlDecoder().decode(l2.substring("fdat 3 9000 ".length())).length, "最後は残りだけ");
        eq(null, io.github.kobaaiapps.waai.core.Files.datLine(3, d, 10000), "終わりの先は無い");
        eq("fend 3 " + io.github.kobaaiapps.waai.core.Files.sha256(d), io.github.kobaaiapps.waai.core.Files.endLine(3, d), "終わり");
        eq("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", io.github.kobaaiapps.waai.core.Files.sha256(new byte[0]), "sha256");
        Object[] s = io.github.kobaaiapps.waai.core.Files.saved("fsaved 3 ok " + b64("C:/Users/x/.own/pc-remote/inbox/2026-11-14/103512_a.jpg"));
        eq("3,ok,C:/Users/x/.own/pc-remote/inbox/2026-11-14/103512_a.jpg", s[0] + "," + s[1] + "," + s[2], "置いた場所");
        s = io.github.kobaaiapps.waai.core.Files.saved("fsaved 4 bad .");
        eq("4,bad,null", s[0] + "," + s[1] + "," + s[2], "断った");
        eq(null, io.github.kobaaiapps.waai.core.Files.saved("fsaved 4 ok ."), "ok なのに場所が無い");
        eq(null, io.github.kobaaiapps.waai.core.Files.saved("fsaved 4 bad " + b64("x")), "断ったのに場所がある");
        eq(null, io.github.kobaaiapps.waai.core.Files.saved("fsaved 4 ok " + b64("a\nb")), "制御の字");
        eq(null, io.github.kobaaiapps.waai.core.Files.saved("fsaved x ok ."), "形");
        java.util.List<String> ps = java.util.Arrays.asList("C:/a/1.jpg", "C:/a/2.pdf");
        eq("見て\n添付: C:/a/1.jpg\n添付: C:/a/2.pdf", io.github.kobaaiapps.waai.core.Files.withPaths("見て", ps), "文＋置いた場所");
        eq("添付: C:/a/1.jpg\n添付: C:/a/2.pdf", io.github.kobaaiapps.waai.core.Files.withPaths("", ps), "文が空でも場所だけ送る");
        StringBuilder big = new StringBuilder();
        for (int i = 0; i < Reply.MAX_TEXT; i++) big.append('あ');
        eq(null, io.github.kobaaiapps.waai.core.Files.withPaths(big.toString(), ps), "長すぎる");
        eq("820 KB", io.github.kobaaiapps.waai.core.Files.size(820 * 1024), "大きさ KB");
        eq("1.2 MB", io.github.kobaaiapps.waai.core.Files.size(1258291), "大きさ MB");
        eq("512 B", io.github.kobaaiapps.waai.core.Files.size(512), "大きさ B");
        eq("Screenshot_1.jpg", io.github.kobaaiapps.waai.core.Files.jpgName("Screenshot_1.png"), "縮めた絵は .jpg");
        eq("photo.jpg", io.github.kobaaiapps.waai.core.Files.jpgName("photo"), "拡張子なし");
        eq("a_b", io.github.kobaaiapps.waai.core.Files.cleanName("a\nb"), "制御の字");
        StringBuilder ln = new StringBuilder();
        for (int i = 0; i < 300; i++) ln.append('x');
        String c = io.github.kobaaiapps.waai.core.Files.cleanName(ln + ".pdf");
        eq(120, c.length(), "長い名前は切る");
        eq(true, c.endsWith(".pdf"), "拡張子は残す");
        eq("file", io.github.kobaaiapps.waai.core.Files.cleanName("  "), "空");
        eq("大きすぎます（20 MB まで）", io.github.kobaaiapps.waai.core.Files.say("big"), "訳の字");
        StringBuilder lp = new StringBuilder("C:/");
        for (int i = 0; i < 520; i++) lp.append('a');
        eq(null, io.github.kobaaiapps.waai.core.Files.saved("fsaved 4 ok " + b64(lp.toString())), "査読 軽微15: 場所は 500 字まで");
        eq(true, io.github.kobaaiapps.waai.core.Files.sayNote("x", true).startsWith("ファイルを送りました"), "査読 重要3: ファイルだけ送った ok は灰色の候補と言わない");
        eq(true, io.github.kobaaiapps.waai.core.Files.sayNote("考え中", false).contains("付けたまま"), "打てなかった＝付けたまま");
        // 2巡: 裏へ回っても担当を持つ（付けたカード・送っている途中・後で送る）＝ファイルの選び・共有の元へ行って戻っても消えない
        eq(true, Conv.holdService(false, 1, false, 0), "付けた札がある＝持つ");
        eq(true, Conv.holdService(true, 0, false, 0), "送っている途中＝持つ");
        eq(true, Conv.holdService(false, 0, true, 0), "後で送るの預かり＝持つ");
        eq(false, Conv.holdService(false, 0, false, 0), "何も無い＝今まで通り止める");
        eq(false, Conv.holdService(false, 2, false, Conv.HOLD_MS), "30 分を過ぎたら止める");
    }

    static void sessions() {
        List<Conv.Item> l = Conv.sessions("sessions " + A + "," + b64("名前") + ",5,s,7 " + B + "," + b64("❓ 問い") + ",9,r,-");
        eq(2, l.size(), "2 件");
        eq(A, l.get(0).lid, "番号");
        eq("名前", l.get(0).title, "名前");
        ok(l.get(0).starred && !l.get(0).recent, "星");
        eq(7L, l.get(0).rid, "返事の札");
        eq(-1L, l.get(1).rid, "札なし");
        ok(l.get(1).recent && l.get(1).asks(), "動いている・❓");
        eq(0, Conv.sessions("sessions -").size(), "無い");
        eq(null, Conv.sessions("sessions local_x,.,5,-,-"), "形の違う番号");
        eq(null, Conv.sessions("sessions " + A + ",.,5,zz,-"), "知らない印");
        eq(null, Conv.sessions("sessions " + A + ",.,x,-,-"), "時刻");
        List<Conv.Item> s = Conv.sortList(l);
        eq(B, s.get(0).lid, "❓ を上");
        List<Conv.Item> l2 = Conv.sessions("sessions " + A + ",.,5,-,- " + B + ",.,9,-,-");
        eq(B, Conv.sortList(l2).get(0).lid, "新しく動いた順");
        eq("claude", l.get(0).src, "5 欄の行は Claude");
        ok(!l.get(0).ro, "5 欄の行は打てる");
        eq(null, Conv.sessions("sessions " + A + ",.,5,o,-"), "5 欄の行に印 o は来ない");
        v4();
    }

    /** sessions 4 の行（6 つ目の欄＝担当・印 o＝読むだけ）・担当の名前と色・絞り込み。 */
    static void v4() {
        List<Conv.Item> l = Conv.sessions("sessions " + A + "," + b64("名前") + ",5,s,7,claude " + B + "," + b64("Codex の会話") + ",9,ro,-,codex");
        eq(2, l.size(), "2 件");
        ok(!l.get(0).ro && "claude".equals(l.get(0).src), "Claude");
        ok(l.get(1).ro && l.get(1).recent && "codex".equals(l.get(1).src), "Codex・読むだけ");
        eq("xyz", Conv.sessions("sessions " + A + ",.,5,-,-,xyz").get(0).src, "知らない係も捨てずに読む");
        eq("xyz", Conv.srcName("xyz"), "知らない係はそのままの字");
        eq(null, Conv.sessions("sessions " + A + ",.,5,-,-,Codex!"), "係の形");
        eq(null, Conv.sessions("sessions " + A + ",.,5,-,-,claude " + B + ",.,9,-,-"), "6 欄と 5 欄を混ぜない");
        eq(null, Conv.sessions("sessions " + A + ",.,5,or,-,codex"), "印の順");
        ok(Conv.sessions("sessions " + A + ",.,5,safo,-,claude") != null, "印 s r a f o の順");
        StringBuilder b = new StringBuilder("sessions");
        for (int i = 0; i < Conv.MAX_LIST_V4; i++) b.append(String.format(" local_%08d-0000-4000-8000-000000000000,.,%d,-,-,codex", i, i));
        eq(Conv.MAX_LIST_V4, Conv.sessions(b.toString()).size(), "6 欄は 64 本まで");
        eq(null, Conv.sessions(b + " local_99999999-0000-4000-8000-000000000000,.,1,-,-,codex"), "65 本は捨てる");
        StringBuilder c = new StringBuilder("sessions");
        for (int i = 0; i < 25; i++) c.append(String.format(" local_%08d-0000-4000-8000-000000000000,.,%d,-,-", i, i));
        eq(null, Conv.sessions(c.toString()), "5 欄の行は今まで通り 24 本まで");
        eq(64, Conv.MAX_LIST_V4, "受け口の SESSIONS_MAX と同じ");
        // 絞り込み
        eq(java.util.Arrays.asList("claude", "codex"), Conv.srcs(l), "係の並び（Claude が先頭）");
        java.util.Set<String> pk = new java.util.HashSet<>();
        eq(2, Conv.pick(l, pk).size(), "選んでいない＝全部");
        pk.add("codex");
        eq(1, Conv.pick(l, pk).size(), "選んだ係だけ");
        eq(B, Conv.pick(l, pk).get(0).lid, "Codex");
        pk.add("claude");
        eq(2, Conv.pick(l, pk).size(), "複数選べる");
        java.util.Set<String> gone = new java.util.HashSet<>(java.util.Collections.singleton("gemini"));
        eq(2, Conv.pick(l, gone).size(), "選んだ係が無い＝全部（空の一覧にしない）");
        eq(1, Conv.pick(l.subList(0, 1), new java.util.HashSet<>(java.util.Collections.singleton("codex"))).size(), "係が 1 つ＝全部");
        ok(Conv.roNote("codex").contains("Codex"), "読むだけの訳");
        // 絞り込み中は選んだ担当だけを出す（他担当の要返事会話は混ぜない）
        java.util.Set<String> onlyCx = new java.util.HashSet<>(java.util.Collections.singleton("codex"));
        java.util.Set<Long> need = new java.util.HashSet<>(java.util.Collections.singleton(7L));
        eq(1, Conv.pick(l, onlyCx, need).size(), "絞り込み中は選んだ係だけ（他係の要返事会話は混ぜない）");
        eq(1, Conv.pick(l, onlyCx, new java.util.HashSet<Long>()).size(), "要返事が無ければ選んだ係だけ");
        // 全部を選んだ＝空（すべて）
        java.util.Set<String> both = new java.util.HashSet<>(java.util.Arrays.asList("claude", "codex"));
        ok(Conv.normPick(both, l).isEmpty(), "全部を選んだ＝すべて");
        eq(1, Conv.normPick(onlyCx, l).size(), "一部はそのまま");
        // 丸カードの並びは決まった順（新しさで入れ替わらない）
        List<Conv.Item> rev = Conv.sessions("sessions " + B + ",.,9,o,-,codex " + A + ",.,5,-,-,zz " + "local_0000000c-0000-4000-8000-00000000000c,.,1,-,-,claude");
        eq(java.util.Arrays.asList("claude", "codex", "zz"), Conv.srcs(rev), "決まった並び");
        eq("閲覧のみの会話です（送っていません）", Conv.sayNote("ro", false, null), "csaid ro の訳");
        srcColors();
        nativeSay();
    }

    /** Codex の会話へ送る（sessions 5 で印 o の無い Codex の会話＝送れる）・訳・Claude のウィンドウの物（モデル・「/」・📎）は出さない。 */
    static void nativeSay() {
        List<Conv.Item> l = Conv.sessions("sessions " + A + ",.,5,-,-,claude " + B + ",.,9,r,-,codex "
                + "local_0000000c-0000-4000-8000-00000000000c,.,1,-,-,local");
        ok(l.get(0).pcWin(), "Claude のアプリの会話＝モデル・「/」・📎 が出る");
        ok(!l.get(1).ro && !l.get(1).pcWin(), "送れる Codex の会話＝欄は出すが Claude の窓の物は出さない");
        ok(l.get(1).nativeSay(), "送れる Codex の会話");
        ok(!l.get(0).nativeSay(), "Claude の会話は今の送り方");
        ok(!Conv.sessions("sessions " + B + ",.,9,o,-,codex").get(0).nativeSay(), "印 o＝読むだけ");
        ok(!Conv.sessions("sessions " + A + ",.,5,a,-").get(0).pcWin(), "エージェントの会話は PC の窓に無い");
        ok(!l.get(2).pcWin(), "6 欄の Claude でない係");
        ok(Conv.nativeSayNote("ok").startsWith("Codex に送りました"), "ok");
        ok(Conv.nativeSayNote("wait").contains("開くと読みます") && Conv.nativeSayNote("wait").contains("取り消"),
                "開いていない（使用中・開けなかった＝訳は言い切らない）");
        ok(Conv.nativeSayNote("stopped").contains("止めた"), "止めた会話");
        ok(Conv.nativeSayNote("pcask").contains("PC の Codex で選んで"), "Codex の問い");
        ok(Conv.nativeSayNote("unknown").contains("承認"), "15 分動かない");
        ok(Conv.nativeSayNote("maybe").contains("分かりません"), "積めたか分からない");
        ok(Conv.nativeSayNote("running").contains("Codex が考え中"), "考え中は Codex の名前で");
        ok(Conv.nativeSayNote("nohint").contains("灰色の候補"), "空の送る");
        ok(Conv.nativeSayNote("busy").contains("前に送った"), "1 本ずつ");
        ok(Conv.nativeSayNote("old").contains("古く"), "順番待ちを知らない古い Codex");
        // 読むだけだった Codex の会話をサーバーの Codex CLI で続ける時の訳
        eq("Gemini Neon", Conv.csaid("csaid local_019a0000-0000-7000-8000-000000000007 nomodel R2VtaW5pIE5lb24")[2], "nomodel の行の名前");
        ok(Conv.agySayNote("nomodel", "Gemini Neon").startsWith("元のモデル（Gemini Neon）で続けられないため送っていません"), "元のモデルの名前を出す");
        ok(Conv.agySayNote("nomodel", null).contains("送っていません") && !Conv.agySayNote("nomodel", null).contains("nomodel"), "名前が分からない時");
        for (String w : new String[]{"inuse", "noresume", "login"}) {
            ok(Conv.sayNote(w, false, null).contains("送っていません") && Conv.agySayNote(w).equals(Conv.sayNote(w, false, null)), "送っていない訳 " + w);
            ok(!io.github.kobaaiapps.waai.core.SrvQ.why(w).contains(w), "預かりの行に内輪の語を出さない " + w);
        }
        ok(!io.github.kobaaiapps.waai.core.SrvQ.why("nomodel").contains("nomodel"), "預かりの行の nomodel");
        ok(Conv.nativeSayNote("inuse").startsWith("この会話は PC の別の画面で開いているため、Wa-Ai からは送れません"), "別の画面が開いている");
        ok(Conv.nativeSayNote("nodir").contains("作業フォルダ"), "作業フォルダが無い");
        ok(Conv.nativeSayNote("none").contains("Codex（CLI）"), "CLI が無い");
        // Codex を読めるサーバーなら、担当が 1 つでも絞り込みと担当の印を出す
        List<Conv.Item> one = Conv.sessions("sessions " + A + ",.,5,-,-,claude");
        ok(Conv.showSrcs(one, true), "Codex を読める受け口＝1 つでも出す");
        ok(!Conv.showSrcs(one, false), "古い受け口＝今まで通り 2 つ以上の時だけ");
        ok(Conv.showSrcs(l, false), "2 つ以上はいつも");
        java.util.Map<String, Boolean> av = new java.util.HashMap<>();
        av.put("codex", false);
        av.put("gcli", true);
        eq(java.util.Arrays.asList("claude", "antigravity"), Conv.chipSrcs(one, av), "接続先で新しく始められる係を足す");
        eq(java.util.Arrays.asList("claude", "codex", "antigravity", "local"), Conv.chipSrcs(l, av), "今は使えなくても会話がある係を残す");
        eq(java.util.Arrays.asList("claude"), Conv.chipSrcs(one, java.util.Collections.<String, Boolean>emptyMap()), "利用可否が来ない受け口は会話のある係だけ");
        List<Conv.Item> google = Conv.sessions("sessions " + A + ",.,5,o,-,gemini "
                + B + ",.,4,al,-,gemini local_0000000c-0000-4000-8000-00000000000c,.,3,a,-,gemini");
        eq(java.util.Arrays.asList("gemini", "antigravity"), Conv.srcs(google), "Antigravity と Gemini は別の絞り込み");
        eq(2, Conv.pick(google, java.util.Collections.singleton("antigravity")).size(), "Antigravity の PC と CLI をまとめる");
        eq(1, Conv.pick(google, java.util.Collections.singleton("gemini")).size(), "以前の Gemini 会話も開ける");
        ok(Conv.hasSrc(one, "claude") && !Conv.hasSrc(one, "codex"), "会話の有る係");
        // Antigravity Desktop（src=gemini, !agent, !ro）も送れるかつ sourceGroup は antigravity を維持
        List<Conv.Item> agySay = Conv.sessions("sessions " + A + ",.,9,r,-,gemini " + B + ",.,8,o,-,gemini");
        ok(agySay.get(0).nativeSay(), "送れる Antigravity Desktop の会話");
        eq("antigravity", agySay.get(0).sourceGroup(), "ro=false でも Antigravity 分類を維持");
        ok(!agySay.get(1).nativeSay(), "印 o の Antigravity は読むだけ");
        eq("antigravity", agySay.get(1).sourceGroup(), "印 o の Antigravity も Antigravity 分類");
        ok(Conv.agySayNote("nohint").contains("Antigravity") && !Conv.agySayNote("nohint").contains("Codex"), "agy nohint");
        ok(Conv.agySayNote("nowin").contains("Antigravity"), "agy nowin");
        ok(Conv.agySayNote("window").contains("Antigravity"), "agy window");
        ok(Conv.agySayNote("nosession").contains("Antigravity") && !Conv.agySayNote("nosession").contains("Claude"), "agy nosession");
        ok(Conv.agySayNote("nobox").contains("Antigravity"), "agy nobox");
        ok(Conv.agySayNote("draft").contains("書きかけ"), "agy draft");
        // 送れる Codex のアプリの会話にも「/」・Antigravity のアプリ・読むだけの Codex には出さない
        ok(l.get(1).slashAllowed(false, false, true), "送れる Codex のアプリの会話は slash3 の受け口なら「/」");
        ok(!l.get(1).slashAllowed(true, true, false) && !l.get(1).slashAllowed(true, true), "slash3 を言わない受け口は今まで通り出さない");
        ok(!agySay.get(0).slashAllowed(true, true, true), "Antigravity のアプリの会話は出さない（送る道で「/」が通るか未確認）");
        ok(!Conv.sessions("sessions " + B + ",.,9,o,-,codex").get(0).slashAllowed(true, true, true), "印 o の Codex（読むだけ）は出さない");
        ok(l.get(0).slashAllowed(false, false, false), "Claude のアプリの会話は今まで通り");
        ok(Conv.agySayNote("ime").contains("日本語入力"), "agy ime");
        ok(Conv.agySayNote("diff").contains("合わなかった") && Conv.agySayNote("dirty").equals(Conv.agySayNote("diff")), "agy diff/dirty");
        ok(Conv.agySayNote("ok").contains("Antigravity") && !Conv.agySayNote("ok").contains("Codex"), "agy ok");
        ok(Conv.agySayNote("error").contains("Antigravity") && !Conv.agySayNote("error").contains("Codex"), "agy error");
        eq(Conv.sayNote("unsafe", false, null), Conv.agySayNote("unsafe"), "agy ほかは共通の訳");
        eq(Conv.sayNote("unsafe", false, null), Conv.nativeSayNote("unsafe"), "ほかは今の訳");
        ok(Conv.nativeSayNote("ok").length() < 60 && Conv.nativeSayNote("wait").length() < 80, "帯に収まる長さ");
    }

    /** 担当の色（意味のある色表）は明るい地・暗い地でくっきり（字の色として 4.5 以上）。 */
    static void srcColors() {
        io.github.kobaaiapps.style.Tokens.Theme t = io.github.kobaaiapps.style.Tokens.UD;
        for (String s : new String[]{"codex", "gemini"}) {
            int lc = Conv.srcColor(s, false, 0, 0), dc = Conv.srcColor(s, true, 0, 0);
            ok(io.github.kobaaiapps.style.Tokens.contrast(lc, t.light.bg) >= 4.5 && io.github.kobaaiapps.style.Tokens.contrast(lc, t.light.card) >= 4.5, s + " 明るい地");
            ok(io.github.kobaaiapps.style.Tokens.contrast(dc, t.dark.bg) >= 4.5 && io.github.kobaaiapps.style.Tokens.contrast(dc, t.dark.card) >= 4.5, s + " 暗い地");
        }
        eq(0x123456, Conv.srcColor("claude", false, 0x123456, 1), "Claude は強めの字の色");
        eq(7, Conv.srcColor("xyz", true, 1, 7), "知らない係は薄い字");
    }

    static void lines() {
        Object[] st = Conv.start("conv " + A + " 3 start");
        eq(A, st[0], "始めの会話");
        eq(3, st[1], "番");
        eq(null, Conv.start("conv ../x 3 start"), "形");
        Conv.Block b = Conv.block("cb 3 1 t 1700000000000 " + b64("Bash\t読む"));
        eq(3, b.gen, "番");
        eq('t', b.kind, "種類");
        eq("Bash", b.toolName(), "道具の名前");
        eq("読む", b.toolDesc(), "説明");
        eq(null, Conv.block("cb 3 1 x 1 " + b64("a")), "知らない種類");
        Conv.Block nb = Conv.block("cb 3 2 n 1700000000000 " + b64("⚠ 取り消しました"));   // 取り消した知らせ
        eq('n', nb.kind, "知らせの種類 n");
        eq("⚠ 取り消しました", nb.text, "知らせの字");
        eq(null, Conv.block("cb 3 1 a 1 !!"), "壊れた字");
        Object[] cs = Conv.state("cs 3 busy");
        eq("busy", cs[1], "考え中");
        eq(null, Conv.state("cs 3 sleepy"), "知らない語");
        Object[] f = Conv.fronted("fronted " + A + " ok");
        eq("ok", f[1], "前に出した");
        eq("PC で前に出しました", Conv.frontNote("ok"), "訳の字");
        eq("今", Conv.ago(1000, 1000 + 59_000), "今");
        eq("5 分前", Conv.ago(0, 5 * 60_000), "分");
        eq("3 時間前", Conv.ago(0, 3 * 3600_000L), "時間");
        eq("2 日前", Conv.ago(0, 49 * 3600_000L), "日");
    }

    /** 会話のパネルから打つ行・訳・書きかけ・ボタンを出すか。 */
    static void say() {
        eq("csay " + A + " " + b64("こんにちは\n二行目"), Conv.csayLine(A, "こんにちは\n二行目", false), "打つ行");
        eq("csay " + A + " . b", Conv.csayLine(A, "", true), "空＝灰色の候補・戻す");
        eq(null, Conv.csayLine("local_x", "a", false), "形の外の番号は送らない");
        eq(null, Conv.csayLine(null, "a", false), "番号が無い");
        eq(null, Conv.csayLine(A, "a\u0007b", false), "制御の字");
        eq(null, Conv.csayLine(A, null, false), "字が無い");
        StringBuilder lng = new StringBuilder();
        for (int i = 0; i <= Reply.MAX_TEXT; i++) lng.append('あ');
        eq(null, Conv.csayLine(A, lng.toString(), false), "長すぎる");
        Object[] r = Conv.csaid("csaid " + A + " ok " + b64("候補の頭"));
        eq(A, r[0], "訳の番号");
        eq("ok", r[1], "訳の語");
        eq("候補の頭", r[2], "候補の頭");
        r = Conv.csaid("csaid " + A + " nohint " + b64("頭"));
        eq(null, r[2], "送れていない時は頭を使わない");
        r = Conv.csaid("csaid " + A + " ok " + b64("a‮b"));
        eq(null, r[2], "書式の字の頭は捨てる");
        eq(null, Conv.csaid("csaid " + A + " OK ."), "語の形");
        eq(null, Conv.csaid("csaid local_x ok ."), "番号の形");
        eq(null, Conv.csaid("csaid " + A + " ok"), "欄の数");
        ok(Conv.sayNote("noq", false, null).contains("最後の文"), "目印が無い");
        ok(Conv.sayNote("noadd", false, null).contains("ボタン"), "4択");
        eq(Reply.say("draft"), Conv.sayNote("draft", false, null), "ほかは返事の板と同じ");
        eq(Reply.hintSay("ok", "頭"), Conv.sayNote("ok", true, "頭"), "空の送る");
        long now = 10_000_000L;
        Reply ask = Reply.parse("reply 5 ask " + (now - 40 * 60_000L) + " - " + b64("名") + " . " + b64("どれ？") + " . " + b64("一") + " " + b64("二"));
        Reply wrap = Reply.parse("reply 6 wrap_up " + (now - 40 * 60_000L) + " - " + b64("名") + " . " + b64("進める？") + " . " + b64("はい"));
        Reply wrap2 = Reply.parse("reply 7 wrap_up " + (now - 60_000L) + " - " + b64("名") + " . " + b64("進める？") + " . " + b64("はい"));
        Reply plain = Reply.parse("reply 8 reply " + (now - 60_000L) + " - " + b64("名") + " " + b64("要約") + " . " + b64("本文"));
        ok(ask != null && wrap != null && wrap2 != null && plain != null, "札を読めた");
        ok(!Conv.showButtons(ask, now), "査読 重要1: 4択も 30 分を過ぎたら出さない（受け口の choices_live が old で断る）");
        Reply ask2 = Reply.parse("reply 9 ask " + (now - 60_000L) + " - " + b64("名") + " . " + b64("どれ？") + " . " + b64("一") + " " + b64("二"));
        ok(Conv.showButtons(ask2, now), "30 分の内の4択");
        // 欄から打ってよいか
        Conv.Board bd = new Conv.Board();
        ok(!Conv.canSend(bd, A, A), "見ていない板");
        bd.watch(A);
        ok(!Conv.canSend(bd, A, A), "始めを受けていない");
        bd.start(A, 1);
        ok(Conv.canSend(bd, A, A), "始めを受けた");
        ok(!Conv.canSend(bd, A, B), "欄の書きかけが別の会話");
        ok(!Conv.canSend(bd, B, B), "板の流れが別の会話");
        ok(!Conv.canSend(bd, null, null), "見たい会話が無い");
        bd.state(1, "busy");
        ok(!Conv.canSend(bd, A, A), "考え中");
        bd.state(1, "idle");
        ok(Conv.canSend(bd, A, A), "考え終わった");
        bd.state(1, "gone");
        ok(!Conv.canSend(bd, A, A), "しまった");
        bd.state(1, "bad");
        ok(!Conv.canSend(bd, A, A), "読めない");
        eq(true, Conv.sayNote("running", false, null).contains("考え中"), "考え中の訳");
        // 「🗨 会話」の丸を押した時に開く会話
        List<Conv.Item> it2 = Conv.sessions("sessions " + A + "," + b64("❓ 問い") + ",5,-,- " + B + "," + b64("ふつう") + ",9,-,7");
        java.util.Set<Long> need = new java.util.HashSet<>();
        eq(A, Conv.oneAsking(it2, need), "❓ の会話が 1 本");
        need.add(7L);
        eq(null, Conv.oneAsking(it2, need), "返事の要る札の会話も足すと 2 本＝一覧");
        it2 = Conv.sessions("sessions " + B + "," + b64("ふつう") + ",9,-,7");
        eq(B, Conv.oneAsking(it2, need), "返事の要る札の会話が 1 本");
        need.clear();
        eq(null, Conv.oneAsking(it2, need), "読むだけの札の会話は数えない");
        eq(null, Conv.oneAsking(null, need), "一覧が無い");
        List<Conv.Item> it3 = Conv.sessions("sessions " + A + "," + b64("ふつう") + ",9,-,- " + B + "," + b64("札あり") + ",5,-,7");
        need.add(7L);
        eq(B, Conv.sortList(it3, need).get(0).lid, "返事の要る札のある会話を上に");
        eq(A, Conv.sortList(it3).get(0).lid, "need 無しは今まで通り（新しい順）");
        // エージェントの窓口
        List<Conv.Item> ag = Conv.sessions("sessions " + A + "," + b64("Gemini・こんにちは") + ",9,ra,- " + B + "," + b64("ふつう") + ",5,sr,-");
        ok(ag.get(0).agent && ag.get(0).recent && !ag.get(1).agent, "印 a");
        eq(null, Conv.sessions("sessions " + A + "," + b64("x") + ",9,ar,-"), "印の順が違う");
        java.util.Map<String, Boolean> av = Conv.agents("agents claude,1 gemini,0 codex,0 local,1");
        eq("{claude=true, gemini=false, codex=false, local=true}", String.valueOf(av), "使えるエージェント");
        eq("{claude=true, gemini=true, codex=true, local=false}", String.valueOf(Conv.agents("agents claude,1 gemini,1 codex,1 local,0")),
                "受け口が Gemini CLI を見つけた時だけ始める釦の候補になる");
        eq(java.util.Arrays.asList("claude", "antigravity"),
                Conv.chipSrcs(java.util.Collections.<Conv.Item>emptyList(), Conv.agents("agents claude,1 gcli,1")),
                "会話専用の受け口は履歴なしでも CLI の検知を絞り込みに使う");
        // 考え中は「後で送る」（canLater）・考え中でなければ今まで通り canSend
        Conv.Board lb = new Conv.Board();
        lb.watch(A);
        lb.start(A, 3);
        lb.state(3, "busy");
        ok(!Conv.canSend(lb, A, A) && Conv.canLater(lb, A, A), "1.55: 考え中＝今は打たない・後で送るは預かれる");
        ok(!Conv.canLater(lb, A, B) && !Conv.canLater(lb, B, B), "1.55: 欄の会話・見たい会話が板の会話と違えば預からない");
        // 考え中の CLI の会話（印 l）はスマホで預からずすぐ送る（サーバーが差し込むか預かる）・ほかの会話と cliq の無いサーバーは今まで通り
        Conv.Item liveIt = Conv.sessions("sessions " + A + "," + b64("CLI") + ",5,ral,-,codex").get(0);
        Conv.Item appIt = Conv.sessions("sessions " + A + "," + b64("アプリ") + ",5,r,-,claude").get(0);
        ok(Conv.canSendBusy(lb, A, A, liveIt, true), "受け口 1.86.21: 考え中の CLI の会話へすぐ送る");
        ok(!Conv.canSendBusy(lb, A, A, liveIt, false) && !Conv.canSendBusy(lb, A, A, appIt, true) && !Conv.canSendBusy(lb, A, B, liveIt, true),
                "受け口 1.86.21: cliq の無い受け口・CLI でない会話・欄の会話が違う時は今まで通り");
        eq("考え中のため、PC が預かりました（答えが終わったら送ります）", Conv.agentSayNote("later"), "受け口 1.86.21: later の訳");
        lb.state(3, "idle");
        ok(!Conv.canSendBusy(lb, A, A, liveIt, true), "受け口 1.86.21: 考え中でなければ普通の送り（canSend）");
        ok(Conv.canSend(lb, A, A) && !Conv.canLater(lb, A, A), "1.55: 考え中が終わった＝送れる（預かった文はこの時に送る）");
        lb.state(3, "gone");
        ok(!Conv.canLater(lb, A, A), "1.55: しまった会話は預からない");
        // 後で送るの判断
        long S = Conv.LATER_SETTLE_MS;
        Conv.Board lb2 = new Conv.Board();
        lb2.watch(A);
        lb2.start(A, 4);
        lb2.state(4, "busy");
        eq(Conv.Later.NONE, Conv.laterStep(null, A, lb2, true, false, false, -1, false, 0), "預かっていない");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, true, false, false, -1, false, 0), "考え中＝待つ");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, false, false, false, -1, false, 0), "重要1: つなぎ直しの間（打てる道が一時無い）も残す");
        eq(Conv.Later.DROP, Conv.laterStep(A, null, lb2, true, false, false, -1, false, 0), "板を閉じた・一覧へ＝やめる");
        eq(Conv.Later.DROP, Conv.laterStep(A, B, lb2, true, false, false, -1, false, 0), "別の会話を見た＝やめる");
        lb2.state(4, "idle");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, true, true, false, 0, false, 0), "軽微4: 考え中が終わってすぐは送らない（Stop のフックで続くことがある）");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, true, true, false, S - 1, false, 0), "落ち着く前");
        eq(Conv.Later.SEND, Conv.laterStep(A, A, lb2, true, true, false, S, false, 0), "落ち着いた＝送る");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, true, true, true, S, false, 0), "軽微3: 4択の答え待ち（受け口は idle と言う）は待つ");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb2, false, false, false, S, false, 0), "道が戻るまで待つ");
        eq(Conv.Later.DROP, Conv.laterStep(A, A, lb2, true, true, false, S, true, 0), "欄が空＝灰色の候補を勝手に送らない（訳を出してやめる）");
        lb2.state(4, "gone");
        eq(Conv.Later.DROP, Conv.laterStep(A, A, lb2, true, false, false, S, false, 0), "軽微5: しまった会話＝やめる");
        // つなぎ直した直後（watch→start・state がまだ無い）は送らない
        Conv.Board lb3 = new Conv.Board();
        lb3.watch(A);
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb3, true, false, false, S * 5, false, 0), "重要A: 始めの行の前（gen -1）は待つ");
        lb3.start(A, 1);
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb3, true, true, false, S * 5, false, 0), "重要A: 始めの直後（state null＝考え中かまだ分からない）は待つ");
        lb3.state(1, "busy");
        eq(Conv.Later.KEEP, Conv.laterStep(A, A, lb3, true, false, false, -1, false, 0), "考え中と分かった＝待つ");
        lb3.state(1, "idle");
        eq(Conv.Later.SEND, Conv.laterStep(A, A, lb3, true, true, false, S, false, 0), "idle と言って落ち着いた＝送る");
        eq(Conv.Later.DROP, Conv.laterStep(A, A, lb3, true, true, false, S, false, Conv.LATER_MAX_MS + 1),
                "再査読 軽微E: 預かって 30 分を過ぎた（画面を消して後で開いた）＝古い文を送らずにやめる");
        eq(0, Conv.agents("agents -").size(), "無い");
        eq(null, Conv.agents("agents bogus,1"), "知らない種類");
        eq(null, Conv.agents("agents claude,4"), "形");
        // 2＝入っているがログインしていない（使える物に数えて灰色にする）
        eq("{claude=true, gemini=true, codex=true, local=false}", String.valueOf(Conv.agents("agents claude,2 gemini,1 codex,2 local,0")),
                "1.74.13: 2 は入っている物");
        eq("[claude, codex]", String.valueOf(Conv.agentsNoLogin("agents claude,2 gemini,1 codex,2 local,0")), "1.74.13: ログインしていない種類");
        eq("[]", String.valueOf(Conv.agentsNoLogin("agents claude,1 gemini,0")), "1.74.13: 今までの行はログイン扱い");
        eq("[]", String.valueOf(Conv.agentsNoLogin("agents claude,4")), "1.74.13: 形が違えば空");
        // 3＝ログイン切れ（使える物に数え、agentsExpired で返す）
        eq("{claude=true, gemini=true, codex=true, local=false}", String.valueOf(Conv.agents("agents claude,3 gemini,2 codex,1 local,0")),
                "1.79: 3 は使える物に数える");
        eq("[claude]", String.valueOf(Conv.agentsExpired("agents claude,3 gemini,2 codex,1 local,0")), "1.79: 3 は expired");
        eq("[gemini]", String.valueOf(Conv.agentsNoLogin("agents claude,3 gemini,2 codex,1 local,0")), "1.79: 2 は noLogin のみ");
        eq("[]", String.valueOf(Conv.agentsExpired("agents claude,4")), "1.79: 形が違えば空");
        Object[] an = Conv.anewed("anewed gemini " + A + " ok");
        eq("gemini", an[0], "種類");
        eq(A, an[1], "番号");
        eq("ok", an[2], "語");
        an = Conv.anewed("anewed codex - none");
        eq(null, an[1], "使えない時は番号なし");
        eq(null, Conv.anewed("anewed codex - ok"), "ok なのに番号が無い");
        eq(null, Conv.anewed("anewed codex " + A + " none"), "断ったのに番号がある");
        eq("anew gemini " + b64("やあ"), Conv.anewLine("gemini", "やあ"), "始める行");
        eq(null, Conv.anewLine("gemini", ""), "空は送らない");
        eq(null, Conv.anewLine("bogus", "x"), "知らない種類");
        eq("Gemini", Conv.agentName("gemini"), "名前");
        ok(Conv.anewNote("none", "codex").contains("Codex"), "使えない訳");
        ok(Conv.agentSayNote("busy").contains("最中"), "答えている最中");
        ok(Conv.frontNote("cli").contains("画面に無い"), "1.53: CLI の会話は前に出せない訳");
        ok(!Conv.showButtons(wrap, now), "判断の箱は 30 分を過ぎたら出さない");
        ok(Conv.showButtons(wrap2, now), "判断の箱");
        ok(!Conv.showButtons(plain, now), "釦の無い札");
        ok(!Conv.showButtons(null, now), "札が無い");
        ok(!Conv.showButtons(ask, now + Reply.MAX_AGE_MS), "3 時間を過ぎた");
        Conv.Drafts d = new Conv.Drafts();
        d.put("pc1", A, "Aの書きかけ");
        d.put("pc1", B, "Bの書きかけ");
        eq("Aの書きかけ", d.get("pc1", A), "会話ごと");
        eq("Bの書きかけ", d.get("pc1", B), "会話ごと B");
        String[] saved = d.save();
        d.put("pc1", A, "");
        eq("", d.get("pc1", A), "空にしたら消える");
        Conv.Drafts e = new Conv.Drafts();
        e.restore(saved);
        eq("Aの書きかけ", e.get("pc1", A), "控えから戻す");
        eq("", e.get("pc2", A), "別の PC には出ない");
        // PC のタブで行き来しても消えない
        e.put("pc2", A, "pc2 の書きかけ");
        eq("Aの書きかけ", e.get("pc1", A), "別の PC で書いても前の PC の書きかけは残る");
        eq("pc2 の書きかけ", e.get("pc2", A), "PC ごと");
        eq(2, e.count("pc1"), "pc1 の数");
        eq(0, e.count("pc9"), "知らない PC");
        e.put("pc3", B, "x");
        e.restore(new String[]{"pc1", A, "上書きしない", "pc1", "local_x", "形の外", "", B, "PC が空"});
        eq("Aの書きかけ", e.get("pc1", A), "今ある書きかけは控えで上書きしない");
        eq("", e.get("pc1", "local_x"), "形の外の番号は戻さない");
        for (int i = 0; i < Conv.Drafts.MAX_PCS + 2; i++) e.put("p" + i, A, "y");
        eq("", e.get("pc1", A), "PC は古い方から捨てる");
        eq("y", e.get("p7", A), "新しい PC は残る");
        eq("", e.get(null, A), "PC が無い");
        for (int i = 0; i < Conv.Drafts.MAX_DRAFTS + 3; i++) d.put("pc1", String.format("local_%08x-0000-4000-8000-00000000000a", i), "x" + i);
        eq("", d.get("pc1", "local_00000000-0000-4000-8000-00000000000a"), "古い方から捨てる");
        eq("x18", d.get("pc1", "local_00000012-0000-4000-8000-00000000000a"), "新しい方は残す");
        sentDraft();
    }

    /**
     * 送れた答えが来たら、画面が開いていなくても担当の書きかけを空にする（Drafts.clearSent）。送った字のままの時だけ・送れていない語は消さない。
     */
    static void sentDraft() {
        Conv.Drafts d = new Conv.Drafts();
        String A = "local_0000000a-0000-4000-8000-00000000000a", B = "local_0000000b-0000-4000-8000-00000000000b";
        d.put("pc1", A, "送った文");
        d.put("pc1", B, "別の会話");
        // 画面が閉じている間に答え（ok）が来た＝画面の onCsaid は走らない。担当だけで空になる
        ok(d.clearSent("pc1", A, "送った文", "ok"), "ok で空にした");
        eq("", d.get("pc1", A), "送った文は残らない");
        eq("別の会話", d.get("pc1", B), "別の会話の書きかけは触らない");
        for (String w : new String[]{"queued", "wait", "later", "maybe"}) {
            d.put("pc1", A, "送った文");
            ok(d.clearSent("pc1", A, "送った文", w), w + " も送れた（預かり・順番待ち・後で）ので空にする");
            eq("", d.get("pc1", A), w + " の後は空");
        }
        for (String w : new String[]{"no", "busy", "full", "down", "", null}) {
            d.put("pc1", A, "送った文");
            ok(!d.clearSent("pc1", A, "送った文", w), "送れていない語 " + w + " は消さない");
            eq("送った文", d.get("pc1", A), w + " の後も欄に残る（送り直せる）");
        }
        d.put("pc1", A, "送った文に書き足した");
        ok(!d.clearSent("pc1", A, "送った文", "ok"), "待つ間に書き足した字は消さない");
        eq("送った文に書き足した", d.get("pc1", A), "書き足しは残る");
        d.put("pc1", A, "送った文  \n\n");
        ok(d.clearSent("pc1", A, "送った文", "ok"), "後ろの空白・空行は Reply.clean で見比べる（onCsaid と同じ）");
        ok(!d.clearSent("pc1", A, "", "ok"), "空の文（灰色の候補）は何もしない");
        ok(!d.clearSent("pc1", A, null, "ok"), "送った字が無い");
        d.put("pc2", A, "送った文");
        ok(!d.clearSent("pc1", A, "送った文", "ok"), "別の PC の書きかけは見ない（pc1 には無い）");
        eq("送った文", d.get("pc2", A), "別の PC は残る");
    }

    static Conv.Block blk(int gen, long seq, char k, String t) {
        return Conv.block("cb " + gen + " " + seq + " " + k + " 1 " + b64(t));
    }

    static String co(int gen, long seq, String oid, char k, long size, String name) {
        return "co " + gen + " " + seq + " 1765400000000 " + oid + " " + k + " " + size + " " + b64(name);
    }

    /** 物の塊は会話の流れの中の 1 行（Row）・同じ oid は 1 つ（大きさが違えば新しい行へ置き換え・同じなら何もしない）。 */
    static void objBoard() {
        Conv.Board bd = new Conv.Board();
        bd.watch(A);
        bd.start(A, 1);
        ok(bd.add(blk(1, 1, 'a', "こんにちは")), "文");
        Conv.Block o1 = io.github.kobaaiapps.waai.core.Objs.co(co(1, 2, "abc000000001", 'i', 100, "a.png"));
        ok(bd.add(o1), "物の塊が流れに入る");
        ok(bd.add(blk(1, 3, 'a', "つづき")), "文");
        ok(!bd.add(io.github.kobaaiapps.waai.core.Objs.co(co(1, 4, "abc000000001", 'i', 100, "a.png"))), "同じ oid・同じ大きさは何もしない");
        eq(3, bd.blocks.size(), "3 行のまま");
        ok(bd.add(io.github.kobaaiapps.waai.core.Objs.co(co(1, 5, "abc000000001", 'i', 200, "a.png"))), "大きさが違えば置き換え");
        eq(3, bd.blocks.size(), "同じ oid は 1 つ");
        eq(200L, bd.blocks.get(2).osize, "新しい大きさの行が一番下（置き換え）");
        ok(bd.add(io.github.kobaaiapps.waai.core.Objs.co(co(1, 6, "abc000000002", 'm', 5, "n.md"))), "別の oid は足す");
        eq(4, bd.blocks.size(), "4 行");
        ok(!bd.add(io.github.kobaaiapps.waai.core.Objs.co(co(2, 7, "abc000000003", 'p', 5, "n.pdf"))), "別の番の塊は受けない");
        List<Conv.Row> rows = Conv.rows(bd.blocks);
        eq(4, rows.size(), "物は道具の束に入らず 1 行ずつ");
        ok(rows.get(2).block.isObj() && rows.get(2).tools == null, "物の行");
        eq(6L, bd.lastSeq(), "最後の通し");
    }

    static void board() {
        Conv.Board bd = new Conv.Board();
        bd.watch(A);
        ok(!bd.add(blk(1, 1, 'u', "前の流れ")), "始めが来るまで塊を受けない");
        ok(!bd.start(B, 1), "別の会話の始めは受けない");
        ok(bd.start(A, 1), "始め");
        ok(bd.add(blk(1, 1, 'u', "一")), "塊");
        ok(!bd.add(blk(1, 1, 'u', "同じ通し")), "同じ通し番号は二度入れない");
        ok(!bd.add(blk(0, 2, 'u', "古い番")), "古い番の塊は捨てる");
        ok(bd.state(1, "busy") && "busy".equals(bd.state), "考え中");
        ok(!bd.state(0, "idle"), "古い番の様子は捨てる");
        for (int i = 2; i < Conv.KEEP + 20; i++) bd.add(blk(1, i, 'a', "x" + i));
        eq(Conv.KEEP, bd.blocks.size(), "持つのは KEEP まで");
        eq(Conv.KEEP + 19L, bd.lastSeq(), "最後の通し");
        ok(bd.start(A, 2) && bd.blocks.isEmpty(), "同じ会話の始め直し（番が上がる）＝空から");
        ok(!bd.start(A, 1), "前の番の始めは受けない");
        bd.watch(B);
        eq(0, bd.blocks.size(), "選び直すと空");
        ok(bd.start(B, 3) && bd.add(blk(3, 1, 'u', "B")), "番が替わっても通しは 1 から");
        bd.watch(A);
        ok(!bd.start(A, 2), "A→B→A: 前の A の番の始めは受けない（監査 軽微10）");
        ok(bd.start(A, 4), "新しい番は受ける");
        bd.fresh();
        bd.watch(A);
        ok(bd.start(A, 1), "新しい接続は番を数え直す");
        eq("その会話を PC で開けませんでした", Conv.frontNote("nosession"), "訳");
    }

    static Conv.Block older(int gen, long seq, char k, String t) {
        return Conv.olderBlock("cbo " + gen + " " + seq + " " + k + " 1 " + b64(t));
    }

    /** もっと前を読む（cbo・cme の読み・頭へ足す・重なり・持つ数・始めまで・失敗の訳・待ち過ぎ・始め直し）。 */
    static void more() {
        eq("-5 u 前", older(3, -5, 'u', "前").seq + " " + older(3, -5, 'u', "前").kind + " " + older(3, -5, 'u', "前").text, "cbo は 0 以下の通しも読む");
        eq(null, Conv.olderBlock("cbo 3 -5 o 1 " + b64("x")), "前の方に物・知らせの種類は来ない");
        eq(null, Conv.olderBlock("cbo 3 x 1 1 " + b64("x")), "形が違えば捨てる");
        eq(null, Conv.block("cb 3 -5 u 1 " + b64("x")), "流れの cb は今まで通り 0 以下を受けない");
        Object[] e = Conv.moreEnd("cme 3 -79 top");
        eq("3 -79 top", e[0] + " " + e[1] + " " + e[2], "cme");
        eq(null, Conv.moreEnd("cme 3 1 what"), "知らない語は捨てる");
        eq(null, Conv.moreEnd("cme 3 1"), "欄が足りない");
        ok(Conv.moreWhy("bad").contains("読めません"), "訳");

        Conv.Board bd = new Conv.Board();
        bd.watch(A);
        eq(null, bd.moreText(), "始めの前は行を出さない");
        bd.start(A, 3);
        eq(Long.MIN_VALUE, bd.moreSeq(0), "塊が無ければ頼まない");
        for (int i = 1; i <= 80; i++) bd.add(blk(3, i, 'a', "x" + i));
        eq("もっと前を読む", bd.moreText(), "頭の行");
        eq(1L, bd.moreSeq(0), "今の一番古い通しを頼む");
        bd.moreSent(1, 0);
        eq("読み込み中…", bd.moreText(), "返事待ち");
        eq(Long.MIN_VALUE, bd.moreSeq(10), "返事待ちの間は頼み直さない");
        ok(!bd.older(older(2, 0, 'u', "古い番")), "番が違えば溜めない");
        for (int s = -79; s <= 0; s++) ok(bd.older(older(3, s, s % 2 == 0 ? 'u' : 'a', "y" + s)), "溜める");
        ok(bd.older(older(3, 5, 'u', "今ある通し")), "溜めはする（足す時に捨てる）");
        eq(-1, bd.moreEnd(3, 7, "more"), "頼んでいない通しの終わりは捨てる");
        eq(80, bd.moreEnd(3, 1, "more"), "頭へ 80 個");
        eq(-79L, bd.blocks.get(0).seq, "古い順");
        eq("y-79", bd.blocks.get(0).text, "字");
        eq(1L, bd.blocks.get(80).seq, "元の頭はその後");
        eq(160, bd.blocks.size(), "重なり（今ある通し）は捨てた");
        ok(bd.moreHeld && bd.cap() == Conv.KEEP_MORE, "前を読んだら持つ数を広げる");
        for (int i = 81; i <= 120; i++) bd.add(blk(3, i, 'a', "x" + i));
        eq(200, bd.blocks.size(), "KEEP を越えても捨てない（KEEP_MORE まで）");
        eq(-79L, bd.blocks.get(0).seq, "前の方は残る");
        // 始めまで
        eq(-79L, bd.moreSeq(0), "次は一番古い通し");
        bd.moreSent(-79, 0);
        bd.older(older(3, -80, 'u', "始め"));
        eq(1, bd.moreEnd(3, -79, "top"), "最後の 1 個");
        eq("最初まで読みました", bd.moreText(), "始めまで読んだ");
        eq(Long.MIN_VALUE, bd.moreSeq(0), "始めまで読んだら頼まない");
        // 一番下を追い始めた＝KEEP まで減らす
        ok(bd.shrink(), "減らした");
        eq(Conv.KEEP, bd.blocks.size(), "KEEP まで");
        eq(120L, bd.lastSeq(), "新しい方は残る");
        ok(!bd.moreTop && !bd.moreHeld && bd.cap() == Conv.KEEP, "始めは持っていない・持つ数は戻る");
        ok(!bd.shrink(), "二度目は何もしない");
        // 失敗・待ち過ぎ
        long s0 = bd.moreSeq(0);
        bd.moreSent(s0, 1000);
        eq(-1, bd.moreEnd(9, s0, "bad"), "別の番の終わりは捨てる");
        eq(0, bd.moreEnd(3, s0, "bad"), "失敗");
        eq(Conv.moreWhy("bad") + "（タップでもう一度）", bd.moreText(), "訳を出す");
        eq(s0, bd.moreSeq(2000), "失敗の後は頼み直せる");
        bd.moreSent(s0, 2000);
        ok(!bd.moreExpire(2000 + Conv.Board.MORE_WAIT_MS - 1), "まだ待つ");
        ok(bd.moreExpire(2000 + Conv.Board.MORE_WAIT_MS), "待ち過ぎ");
        eq(Conv.moreWhy("timeout") + "（タップでもう一度）", bd.moreText(), "待ち過ぎの訳");
        bd.moreSent(s0, 5000);
        bd.moreFail("send");
        ok(!bd.moreBusy() && "send".equals(bd.moreErr), "送れなかった");
        bd.moreSent(s0, 6000);
        bd.moreEnd(3, s0, "no");
        eq(Conv.moreWhy("no"), bd.moreText(), "読めない会話は押し直しを勧めない");
        // 持つ数の上限（KEEP_MORE）を越える前の方は、足す物の古い方を捨てる（今見ている所の塊は捨てない）
        Conv.Board big = new Conv.Board();
        big.watch(B);
        big.start(B, 1);
        for (int i = 1; i <= Conv.KEEP; i++) big.add(blk(1, i, 'a', "x" + i));
        int rounds = 0;
        for (long s; rounds < 20 && (s = big.moreSeq(rounds)) != Long.MIN_VALUE; rounds++) {
            big.moreSent(s, rounds);
            for (int i = 1; i <= Conv.MORE_ASK + 20; i++) big.older(older(1, s - i, 'u', "z" + (s - i)));
            big.moreEnd(1, s, "more");
        }
        eq(Conv.KEEP_MORE, big.blocks.size(), "KEEP_MORE まで");
        eq((Conv.KEEP_MORE - Conv.KEEP) / (Conv.MORE_ASK + 20), rounds, "上限に着いたら頼むのをやめる");
        eq(Long.MIN_VALUE, big.moreSeq(100), "持ちきれない間は頼まない");
        eq(Conv.moreWhy("full"), big.moreText(), "持ちきれない訳");
        eq((long) Conv.KEEP, big.lastSeq(), "新しい方は捨てない");
        big.add(blk(1, Conv.KEEP + 1, 'a', "新"));
        eq(Conv.KEEP_MORE, big.blocks.size(), "流れの塊が来たら古い方から捨てる");
        // 始め直し・選び直しで忘れる
        bd.moreSent(5, 0);
        ok(bd.start(A, 4), "始め直し");
        ok(!bd.moreBusy() && !bd.moreHeld && bd.moreErr == null && !bd.moreTop, "前の方の覚えは捨てる");
        eq(-1, bd.moreEnd(3, 5, "more"), "前の番の終わりは捨てる");
    }

    /** Link が cbo・cme を受け手へ渡す（caps に cmore の接続だけ・署名の合わない行は切る）。 */
    static void moreLink() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 9);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final io.github.kobaaiapps.waai.core.Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final io.github.kobaaiapps.waai.core.Pipe.Sink sink = new io.github.kobaaiapps.waai.core.Pipe.Sink() {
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
        io.github.kobaaiapps.waai.core.Link link = new io.github.kobaaiapps.waai.core.Link(new io.github.kobaaiapps.waai.core.Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new io.github.kobaaiapps.waai.core.Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Listener() {
            public void state(io.github.kobaaiapps.waai.core.Link.State s) {
            }

            public void released() {
            }

            public void convOlder(Conv.Block b) {
                synchronized (got) {
                    got.add("cbo/" + b.seq + "/" + b.text);
                }
            }

            public void convMoreEnd(int gen, long seq, String word) {
                synchronized (got) {
                    got.add("cme/" + gen + "/" + seq + "/" + word);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv", "cbo 2 0 u 1 " + b64("言わない接続"), "cme 2 1 more"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(150);
        ok(!link.cmoreOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "cmore を言わない接続の cbo・cme は使わない");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf cmore", "caps wheelf conv cmore", "cbo 2 -3 a 1 " + b64("前"), "cbo 2 x a 1 " + b64("形違い"), "cme 2 1 top"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 2) break;
            }
            Thread.sleep(10);
        }
        ok(link.cmoreOk(), "caps の cmore（conv と一緒）");
        synchronized (got) {
            eq("[cbo/-3/前, cme/2/1/top]", got.toString(), "cbo・cme を渡す（形の違う行は読み飛ばす）");
        }
        link.stop();
    }

    /** サーバー（caps topen）: 「topen <lid> auto」の行・「topened <lid> <語> <開き方|->」の読み・訳の字・語 pcterm の字。 */
    static void topen() {
        String L = "local_6216ad21-84f8-426d-b6ce-4e4f95969ef8";
        eq("topen " + L + " auto", Conv.topenLine(L), "行");
        eq(null, Conv.topenLine("local_x"), "形の外は送らない");
        eq(null, Conv.topenLine(null), "番号なし");
        Object[] t = Conv.topened("topened " + L + " ok fork");
        eq(L, t[0], "番号");
        eq("ok", t[1], "語");
        eq("fork", t[2], "開き方");
        eq(null, Conv.topened("topened " + L + " nocli -")[2], "- は開いていない");
        eq(null, Conv.topened("topened " + L + " ok open"), "知らない開き方");
        eq(null, Conv.topened("topened " + L + " ok"), "語が足りない");
        eq(null, Conv.topened("topened local_x ok fork"), "番号の形");
        eq("別の会話として開きました（元の会話はそのまま）", Conv.topenNote("ok", "fork"), "別の会話");
        eq("PC のターミナルで開きました（同じ会話）", Conv.topenNote("ok", "attach"), "同じ会話");
        eq("このAIはターミナルで続けられません", Conv.topenNote("nocli", null), "続けられない AI");
        ok(Conv.topenNote("zzz", null).contains("zzz"), "知らない語はそのまま");
        // 語 pcterm（PC のターミナルで開いている間は Wa-Ai から送らない）: CLI の会話・会話のパネル・Antigravity・止めるの訳
        String P = "PC のターミナルで開いているため、Wa-Ai からは送れません（ターミナルを閉じると送れます）";
        eq(P, Conv.PCTERM_NOTE(), "字");
        eq(P, Conv.cliSayNote("pcterm"), "CLI の会話へ送った訳");
        eq(P, Conv.sayNote("pcterm", false, null), "会話の板の訳");
        eq(P, Conv.agySayNote("pcterm"), "Antigravity の訳");
        ok(Conv.cliDidNote("stop", "pcterm").contains("PC のターミナル"), "止めるの訳");
    }

    /** サーバー（caps topen）: topened の行は caps に topen（conv と一緒）を言った接続の物だけ渡す・形の違う行は読み飛ばす。 */
    static void topenLink() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 11);
        final String nonce = "0f0e0d0c0b0a09080706050403020101";
        final String L = "local_6216ad21-84f8-426d-b6ce-4e4f95969ef8";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final io.github.kobaaiapps.waai.core.Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final io.github.kobaaiapps.waai.core.Pipe.Sink sink = new io.github.kobaaiapps.waai.core.Pipe.Sink() {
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
        io.github.kobaaiapps.waai.core.Link link = new io.github.kobaaiapps.waai.core.Link(new io.github.kobaaiapps.waai.core.Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new io.github.kobaaiapps.waai.core.Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new io.github.kobaaiapps.waai.core.Link.Listener() {
            public void state(io.github.kobaaiapps.waai.core.Link.State s) {
            }

            public void released() {
            }

            public void topened(String lid, String word, String how) {
                synchronized (got) {
                    got.add(lid.substring(0, 8) + "/" + word + "/" + how);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", "caps wheelf conv"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        ok(!link.topenOk(), "caps に無ければ偽");
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv topen", "topened " + L + " ok attach", "topened " + L + " ok open", "topened " + L + " nocli -"}) {
            w.append(body).append(' ').append(io.github.kobaaiapps.waai.core.Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 2) break;
            }
            Thread.sleep(10);
        }
        ok(link.topenOk(), "caps の topen（conv と一緒）");
        synchronized (got) {
            eq("[local_62/ok/attach, local_62/nocli/null]", got.toString(), "topened を渡す（形の違う行は読み飛ばす）");
        }
        link.stop();
    }

    static void rows() {
        List<Conv.Block> l = new ArrayList<>();
        l.add(blk(1, 1, 'u', "やって"));
        l.add(blk(1, 2, 't', "Bash\t読む"));
        l.add(blk(1, 3, 'a', "読みました"));
        l.add(blk(1, 4, 't', "Read\ta.md"));
        l.add(blk(1, 5, 't', "Edit\ta.md"));
        l.add(blk(1, 6, 't', "Bash\t試す"));
        List<Conv.Row> r = Conv.rows(l);
        eq(4, r.size(), "続いた道具は1つに畳む");
        eq(1, r.get(1).tools.size(), "1つだけの道具");
        eq("Bash: 読む", Conv.toolLine(r.get(1).tools.get(0)), "道具の1行");
        eq(3, r.get(3).tools.size(), "3つを畳む");
        eq("ツール 3 件（Read・Edit・Bash）", Conv.toolsLabel(r.get(3).tools), "畳んだ札の字");
        eq("Read", Conv.toolLine(blk(1, 9, 't', "Read\t")), "説明が無い時は名前だけ");
        eq(4L, r.get(3).key, "行の鍵＝最初の通し（開いた畳みを覚える）");
    }
}
