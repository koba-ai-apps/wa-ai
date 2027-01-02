import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.CtxBar;
import io.github.kobaaiapps.waai.core.Objs;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Side;

/**
 * 会話のサイドバー（core/Side）の試験（javac と java だけ）。行の読み（ctx・todo・term＝PC 版 pc-client の tests_side.rs と同じ場面）・
 * 置き場（番で重複を除く・上限）・項目と並び・流れから作る物（変わったファイル・文書・添付ファイル）・向きでの出し方・side を言わないサーバーへ送らない。
 */
public class SideTest {
    static int n;
    static final String LID = "local_0000000a-0000-4000-8000-00000000000a";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String enc(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String rep(String s, int k) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < k; i++) b.append(s);
        return b.toString();
    }

    public static void main(String[] a) {
        ctx();
        todo();
        term();
        store();
        sections();
        fromFlow();
        layout();
        gate();
        System.out.println("SideTest ok " + n);
    }

    static void ctx() {
        Side.Ev e = Side.parse("ctx " + LID + " 118400 200000");
        eq('c', e.kind, "ctx の種類");
        eq(LID, e.lid, "会話");
        eq(118400L, e.ctx.used, "使った");
        eq(200000L, e.ctx.window, "窓");
        eq("59%（118400 / 200000）", Side.ctxText(e.ctx), "字");
        e = Side.parse("ctx " + LID + " 5 -");
        eq(0L, e.ctx.window, "窓が - ＝数だけ");
        eq("5 トークン", Side.ctxText(e.ctx), "窓が分からない字（N トークンの数だけ）");
        ok(!CtxBar.hasBar(e.ctx) && CtxBar.percent(e.ctx) == -1 && CtxBar.fill(e.ctx) == 0, "窓が分からなければバーも％も出さない");
        // ％は四捨五入・塗りは 0〜100・80% 黄・90% 赤（使用量のバーより早く赤）
        eq(59L, CtxBar.percent(Side.parse("ctx " + LID + " 118400 200000").ctx), "％は四捨五入");
        eq(0, CtxBar.step(Side.parse("ctx " + LID + " 7940 10000").ctx), "79.4% は強め");
        eq(1, CtxBar.step(Side.parse("ctx " + LID + " 7950 10000").ctx), "79.5%（丸めて 80）は黄");
        eq(1, CtxBar.step(Side.parse("ctx " + LID + " 8900 10000").ctx), "89% は黄");
        eq(2, CtxBar.step(Side.parse("ctx " + LID + " 8950 10000").ctx), "89.5%（丸めて 90）は赤");
        eq(2, CtxBar.step(Side.parse("ctx " + LID + " 9400 10000").ctx), "94% でも赤（使用量は 95 から）");
        eq(130L, CtxBar.percent(Side.parse("ctx " + LID + " 13000 10000").ctx), "100 を越えた％はそのまま数字に");
        eq(100.0, CtxBar.fill(Side.parse("ctx " + LID + " 13000 10000").ctx), "塗りは 100 に丸める");
        eq(0.0, CtxBar.fill(Side.parse("ctx " + LID + " 0 10000").ctx), "0 は塗らない");
        eq(-1.0, Side.parse("ctx " + LID + " 5 0").ctx.percent(), "窓 0 は％を出さない");
        eq("使用量はまだありません", Side.ctxText(null), "まだ来ていない");
        // ctx <番号> <使った|-> <ウィンドウ|-> <x|e|->
        Side.Ctx wx = Side.parse("ctx " + LID + " 118400 200000 x").ctx;
        eq("59%（118400 / 200000）", Side.ctxText(wx), "x＝AI が言った窓はバー・％");
        ok(CtxBar.hasBar(wx) && !wx.estimated, "x はバーが出る");
        Side.Ctx we = Side.parse("ctx " + LID + " 118400 200000 e").ctx;
        // 推定のウィンドウでもバーを出す（色を付けない灰色の塗り・「推定」と「枠は推定です」）。20 万を超えた 100 万の推定は確かな枠と同じ
        ok(we.estimated && CtxBar.hasBar(we) && CtxBar.isEstimate(we) && CtxBar.percent(we) == 59 && CtxBar.fill(we) > 59 - 0.5, "e＝推定の窓でもバーは出す");
        eq(io.github.kobaaiapps.waai.core.UsageBar.GRAY, CtxBar.step(we), "推定は色を付けない（灰色）");
        eq("59% 推定（118400 / 約 200000・枠は推定です）", Side.ctxText(we), "推定の字");
        Side.Ctx wh = Side.parse("ctx " + LID + " 9500000 10000000 e").ctx;
        eq(io.github.kobaaiapps.waai.core.UsageBar.GRAY, CtxBar.step(wh), "枠が 1000 万の推定でも黄・赤にしない");
        Side.Ctx big = Side.parse("ctx " + LID + " 472969 1000000 e").ctx;
        ok(big.estimated && !CtxBar.isEstimate(big) && CtxBar.hasBar(big), "使った量が 20 万を超えた 100 万の推定は確かな枠");
        eq("47%（472969 / 1000000）", Side.ctxText(big), "確かな枠と同じ字（推定の字を付けない）");
        eq(io.github.kobaaiapps.waai.core.UsageBar.NORMAL, CtxBar.step(big), "色の段も確かな枠と同じ（灰色にしない）");
        eq(io.github.kobaaiapps.waai.core.UsageBar.FAIL, CtxBar.step(Side.parse("ctx " + LID + " 950000 1000000 e").ctx), "確かな 100 万は 90% 以上で赤");
        ok(CtxBar.isEstimate(Side.parse("ctx " + LID + " 200000 1000000 e").ctx), "ちょうど 20 万は超えていない＝推定のまま");
        ok(CtxBar.isEstimate(Side.parse("ctx " + LID + " 300000 200000 e").ctx), "枠が 20 万の推定は推定のまま");
        ok(!CtxBar.isEstimate(Side.parse("ctx " + LID + " 472969 1000000 x").ctx), "x は確か");
        Side.Ctx wn = Side.parse("ctx " + LID + " 5 - e").ctx;
        ok(!wn.estimated && "5 トークン".equals(Side.ctxText(wn)) && !CtxBar.hasBar(wn), "窓が無ければ推定の印も無い");
        Side.Ctx wu = Side.parse("ctx " + LID + " - - -").ctx;
        ok(!wu.usedKnown() && !CtxBar.hasBar(wu) && "—（不明）".equals(Side.ctxText(wu)), "圧縮の直後＝使った量が不明は数字もバーも出さない");
        ok(!Side.parse("ctx " + LID + " - 200000 e").ctx.usedKnown(), "使った量が不明（窓があっても）");
        for (String bad : new String[]{"ctx " + LID + " 5 6 y", "ctx " + LID + " x 6 x", "ctx " + LID + " 5 6 x x", "ctx " + LID + " - 6", "ctx " + LID + " 5", "ctx " + LID + " 5 6 7", "ctx " + LID + " -1 100", "ctx " + LID + " x 100",
                "ctx " + LID + " 5 y", "ctx " + LID + " 1234567890123456789 -", "ctx local_bad 5 -", "ctx " + LID.toUpperCase() + " 5 -"}) {
            eq(null, Side.parse(bad), bad);
        }
    }

    static void todo() {
        String json = "[{\"t\":\"調べる\",\"s\":\"completed\"},{\"t\":\"直す\",\"s\":\"in_progress\"},{\"t\":\"試す\",\"s\":\"pending\"}]";
        Side.Ev e = Side.parse("todo " + LID + " " + enc(json));
        eq('t', e.kind, "todo の種類");
        eq(3, e.todos.size(), "3 つ");
        eq("調べる", e.todos.get(0).text, "字");
        eq(Side.COMPLETED, e.todos.get(0).state, "済み");
        eq(Side.IN_PROGRESS, e.todos.get(1).state, "作業中");
        eq(Side.PENDING, e.todos.get(2).state, "まだ");
        eq(2, Side.tasksLeft(e.todos), "残り");
        eq(0, Side.parse("todo " + LID + " " + enc("[]")).todos.size(), "空の配列＝無い");
        // 形の合わない 1 つは捨てて残りは読む・知らない欄は読み飛ばす
        String mixed = "[{\"t\":\"a\",\"s\":\"done\"},{\"t\":\"\",\"s\":\"pending\"},{\"t\":5,\"s\":\"pending\"},\"x\",{\"t\":\"ok\",\"s\":\"pending\",\"extra\":1}]";
        e = Side.parse("todo " + LID + " " + enc(mixed));
        eq(1, e.todos.size(), "合う物だけ");
        eq("ok", e.todos.get(0).text, "合う物の字");
        // 字の掃除: 制御の字・向きの字・幅の無い字は消し、空白は 1 つに
        String dirty = "[{\"t\":\"a\u202eb\u200bc\\n\\td  e\\u0007\",\"s\":\"pending\"}]";
        eq("abc d e", Side.parse("todo " + LID + " " + enc(dirty)).todos.get(0).text, "掃除");
        // 数の上限・字の上限
        StringBuilder many = new StringBuilder("[");
        for (int i = 0; i < 60; i++) many.append(i > 0 ? "," : "").append("{\"t\":\"t").append(i).append("\",\"s\":\"pending\"}");
        eq(Side.TODO_MAX, Side.parse("todo " + LID + " " + enc(many.append("]").toString())).todos.size(), "50 まで");
        String t = Side.parse("todo " + LID + " " + enc("[{\"t\":\"" + rep("あ", 300) + "\",\"s\":\"pending\"}]")).todos.get(0).text;
        eq(Side.TODO_TEXT_MAX + 1, t.codePointCount(0, t.length()), "200 字＋…");
        ok(t.endsWith("…"), "…で終わる");
        for (String bad : new String[]{"todo " + LID, "todo " + LID + " " + enc("[]") + " extra", "todo " + LID + " .",
                "todo " + LID + " " + enc("{\"t\":\"x\",\"s\":\"pending\"}"), "todo " + LID + " " + enc("["), "todo " + LID + " !!!",
                "todo " + LID + " " + rep("A", Side.B64_MAX + 1), "todo local_x " + enc("[]")}) {
            eq(null, Side.parse(bad), bad);
        }
    }

    static void term() {
        Side.Ev e = Side.parse("term " + LID + " 7 " + enc("{\"c\":\"cargo test\",\"o\":\"ok\\nall passed\",\"ok\":true,\"ms\":1796871600000}"));
        eq('r', e.kind, "term の種類");
        eq(7L, e.term.n, "番");
        eq("cargo test", e.term.command, "命令");
        eq("ok\nall passed", e.term.output, "結果");
        eq(true, e.term.ok, "成功");
        eq(1796871600000L, e.term.ms, "時刻");
        e = Side.parse("term " + LID + " 8 " + enc("{\"c\":\"ls\",\"o\":\"\",\"ok\":false,\"ms\":5}"));
        eq("", e.term.output, "結果が空");
        eq(false, e.term.ok, "失敗");
        // 掃除: 命令は 1 行に・結果は改行を残して制御の字と向きの字を消す・CRLF は LF
        String dirty = "{\"c\":\"echo \u202ea\\n b\",\"o\":\"x\\r\\ny\\u0000\u200bz\\u001b[0m\\r\\n\\r\\n\",\"ok\":true,\"ms\":1}";
        e = Side.parse("term " + LID + " 9 " + enc(dirty));
        eq("echo a b", e.term.command, "命令の掃除");
        eq("x\nyz[0m", e.term.output, "結果の掃除");
        String big = "{\"c\":\"x\",\"o\":\"" + rep("a", Side.TERM_OUT_MAX + 100) + "\",\"ok\":true,\"ms\":1}";
        eq(Side.TERM_OUT_MAX + 1, Side.parse("term " + LID + " 10 " + enc(big)).term.output.length(), "結果の字の上限");
        String okj = "{\"c\":\"ls\",\"o\":\"\",\"ok\":true,\"ms\":1}";
        for (String bad : new String[]{"term " + LID + " " + enc(okj), "term " + LID + " x " + enc(okj), "term " + LID + " 1 " + enc("[1]"),
                "term " + LID + " 1 " + enc("{\"o\":\"\",\"ok\":true,\"ms\":1}"), "term " + LID + " 1 " + enc("{\"c\":\"\",\"o\":\"\",\"ok\":true,\"ms\":1}"),
                "term " + LID + " 1 " + enc("{\"c\":\"\u202e\",\"o\":\"\",\"ok\":true,\"ms\":1}"), "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"ok\":true,\"ms\":1}"),
                "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"o\":1,\"ok\":true,\"ms\":1}"), "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"o\":\"\",\"ok\":\"yes\",\"ms\":1}"),
                "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"o\":\"\",\"ok\":true,\"ms\":-1}"), "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"o\":\"\",\"ok\":true,\"ms\":1.5}"),
                "term " + LID + " 1 " + enc("{\"c\":\"ls\",\"o\":\"\",\"ok\":true}"), "term " + LID + " 1 " + rep("B", Side.B64_MAX + 1), "term local_x 1 " + enc(okj)}) {
            eq(null, Side.parse(bad), bad);
        }
        ok(Side.isLine("ctx a") && Side.isLine("todo a") && Side.isLine("term a"), "side の行");
        ok(!Side.isLine("terr a") && !Side.isLine("tout a") && !Side.isLine("cs 1 busy") && !Side.isLine(null), "ターミナルの画面の行（terr・tout）・会話の行は別");
    }

    static Side.Ev termEv(long n, String c, String o, boolean ok) {
        return Side.parse("term " + LID + " " + n + " " + enc("{\"c\":\"" + c + "\",\"o\":\"" + o + "\",\"ok\":" + ok + ",\"ms\":1000}"));
    }

    static void store() {
        Side.Store s = new Side.Store();
        eq(null, s.of(LID).ctx, "まだ何も無い");
        eq(0, s.of(null).terms.size(), "会話が無い");
        long v0 = s.version();
        s.put(Side.parse("ctx " + LID + " 118400 200000"));
        s.put(termEv(2, "b", "B", true));
        s.put(termEv(1, "a", "A", false));
        s.put(termEv(2, "b", "B2", true));
        ok(s.version() > v0, "変わると版が上がる");
        Side.Got g = s.of(LID);
        eq(2, g.terms.size(), "番で重複を除く");
        eq("a", g.terms.get(0).command, "番の順");
        eq("B2", g.terms.get(1).output, "同じ番は新しい方");
        eq(118400L, g.ctx.used, "ctx");
        for (int i = 3; i < Side.TERM_KEEP + 10; i++) s.put(termEv(i, "c", "", true));
        eq(Side.TERM_KEEP, s.of(LID).terms.size(), "上限");
        eq(10L, s.of(LID).terms.get(0).n, "古い方から捨てる（1〜209 の 209 件→10〜209）");
        s.put(Side.parse("todo " + LID + " " + enc("[{\"t\":\"x\",\"s\":\"pending\"}]")));
        eq(1, s.of(LID).todos.size(), "todo");
        s.put(Side.parse("todo " + LID + " " + enc("[]")));
        eq(0, s.of(LID).todos.size(), "空の配列で消える");
        s.clear();
        eq(null, s.of(LID).ctx, "空にした");
        eq(0, s.of(LID).terms.size(), "空にした term");
    }

    static void sections() {
        eq("[0, 1, 2, 4]", Arrays.toString(Side.sections(false)), "タスクが無い時の並び");
        eq("[0, 1, 2, 3, 4]", Arrays.toString(Side.sections(true)), "タスクがある時の並び");
        List<String> labels = new ArrayList<>();
        for (int s : Side.sections(true)) labels.add(Side.label(s));
        eq("[変わったファイル, ターミナルの出力, ファイル, タスク, 詳細]", labels.toString(), "見出し（user 12/12 の並び）");
        ok(Side.openByDefault(Side.CHANGED), "変わったファイルは既定で開く");
        ok(!Side.openByDefault(Side.TERMINAL) && !Side.openByDefault(Side.FILES) && !Side.openByDefault(Side.TASKS) && !Side.openByDefault(Side.DETAILS), "ほかは閉じて始まる");
    }

    static Conv.Block tool(long seq, String text) {
        return Conv.block("cb 1 " + seq + " t 1000 " + enc(text));
    }

    static void fromFlow() {
        List<Conv.Block> bl = new ArrayList<>();
        bl.add(Conv.block("cb 1 1 u 1000 " + enc("直して")));
        bl.add(tool(2, "Edit\tsrc/a.rs\n+新しい\n-古い\n 前後"));
        bl.add(tool(3, "Bash\tテストを走らせる"));
        bl.add(tool(4, "Write\tdocs/memo.md\n+# 題\n+本文\n⋯ 20 行"));
        bl.add(tool(5, "Edit\tsrc/a.rs\n+もう1行"));
        bl.add(tool(6, "Edit\t"));   // 名前の無い直しは数えない
        bl.add(tool(7, "Write\tdocs/memo.md\n+# 新しい題"));
        bl.add(Objs.co("co 1 8 1000 0123456789ab i 2048 " + enc("shot.png")));
        List<Side.Change> ch = Side.changes(bl);
        eq(2, ch.size(), "同じ道はまとめる");
        eq("src/a.rs", ch.get(0).path, "出た順");
        eq(2, ch.get(0).added, "足した行");
        eq(1, ch.get(0).removed, "消した行");
        eq("[+新しい, -古い,  前後, ⋯, +もう1行]", ch.get(0).diff.toString(), "差分は ⋯ で続ける");
        eq("docs/memo.md", ch.get(1).path, "Write も");
        List<Side.Doc> docs = Side.docs(bl);
        eq(1, docs.size(), "同じ名前は 1 つ");
        eq("# 新しい題\n", docs.get(0).body, "新しい方で置き換える");
        bl.remove(6);
        docs = Side.docs(bl);
        ok(docs.get(0).body.startsWith("# 題\n本文\n") && docs.get(0).body.contains("途中まで"), "途中までの印");
        List<Conv.Block> objs = Side.attachments(bl);
        eq(1, objs.size(), "添付ファイル");
        eq("shot.png", objs.get(0).text, "名前");
        eq(0, Side.changes(null).size() + Side.docs(null).size() + Side.attachments(null).size(), "流れが無い");
        eq("[model.rs, pc-client/app/src]", Arrays.toString(Side.splitPath("pc-client/app/src/model.rs")), "道を分ける");
        eq("[a.md, C:\\Users\\x]", Arrays.toString(Side.splitPath("C:\\Users\\x\\a.md")), "\\ も");
        eq("[README.md, ]", Arrays.toString(Side.splitPath("README.md")), "フォルダ無し");
        eq("[sub, dir]", Arrays.toString(Side.splitPath("dir/sub/")), "末尾の区切り");
        eq(null, Side.dateTime(0), "作った時刻が分からない");
        ok(Side.dateTime(1796871600000L).matches("\\d{4}/\\d{2}/\\d{2} \\d{2}:\\d{2}"), "作った時刻の形");
    }

    static void layout() {
        ok(Side.wide(800, 400), "横画面");
        ok(!Side.wide(400, 800) && !Side.wide(500, 500), "縦画面・正方形は下から");
        eq(960, Side.rightWidth(2400, 2.625f), "画面の 40%");
        eq(735, Side.rightWidth(1500, 2.625f), "最小 280dp");
        eq(600, Side.rightWidth(600, 2.625f), "画面の幅は越えない");
        eq(1200, Side.sheetHeight(2000), "画面の 60%");
        ok(Side.sheetAfterTurn(false, false, true), "縦のままなら開いたまま");
        ok(!Side.sheetAfterTurn(false, true, true), "縦→横は右に並べる（引き出しは閉じる）");
        ok(!Side.sheetAfterTurn(true, false, true), "横→縦は閉じた形");
        ok(Side.shown(true, true, true, true, false), "横画面は覚えた開き具合");
        ok(!Side.shown(true, true, true, false, true), "横画面で閉じていれば出さない");
        ok(Side.shown(true, true, false, true, true) && !Side.shown(true, true, false, true, false), "縦画面は引き出した時だけ");
        ok(!Side.shown(false, true, true, true, true), "side を言わない古い受け口では出さない");
        ok(!Side.shown(true, false, true, true, true), "一覧・新しい会話の間は出さない");
    }

    static class FakeTcp implements Out.Tcp {
        final java.util.Set<String> caps;
        final List<String> sent = new ArrayList<>();

        FakeTcp(String... c) {
            caps = new java.util.HashSet<>(Arrays.asList(c));
        }

        public boolean up() { return true; }
        public boolean send(String line) { sent.add(line); return true; }
        public void move(int dx, int dy) { }
        public boolean choices() { return true; }
        public boolean conv() { return caps.contains("conv"); }
        public boolean side() { return caps.contains("side"); }
        public boolean ctxu() { return caps.contains("ctxu"); }
    }

    static Out out(FakeTcp wifi) {
        Out o = new Out(new FakeTcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }
        }, new Out.Runner() {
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

    static void gate() {
        FakeTcp old = new FakeTcp("conv", "convsay");
        Out o = out(old);
        eq(Out.Res.DOWN, o.conv(Side.CMD_ON), "side を言わない受け口へ side 1 を送らない（知らない命令で切られる）");
        ok(!o.canSide(), "言わない受け口は出さない");
        FakeTcp neu = new FakeTcp("conv", "convsay", "side");
        o = out(neu);
        eq(Out.Res.OK, o.conv(Side.CMD_ON), "side の受け口へは送る");
        eq(Out.Res.DOWN, o.conv("side 0"), "PC 版と同じく 1 だけ（0 は送らない）");
        eq(Out.Res.DOWN, o.conv("side"), "形の違う side は送らない");
        ok(o.canSide(), "使える");
        eq("[side 1]", neu.sent.toString(), "送った行");
        ok(!out(new FakeTcp("side")).canSide(), "会話の板が無ければ出ない");
        eq("side 1", Side.CMD_ON, "PC 版（pc-client の cmd_side）と同じ語");
        eq("side 2", Side.CMD_WIDE, "PC 版（pc-client の cmd_side_wide）と同じ語");
        eq(Out.Res.DOWN, out(new FakeTcp("conv", "convsay", "side")).conv(Side.CMD_WIDE), "ctxu を言わない受け口へ side 2 は送らない");
        FakeTcp wide = new FakeTcp("conv", "convsay", "side", "ctxu");
        o = out(wide);
        eq(Out.Res.OK, o.conv(Side.CMD_WIDE), "ctxu の受け口へは side 2 を送る");
        ok(o.canCtxu() && !out(neu).canCtxu() && !out(new FakeTcp("conv", "ctxu")).canCtxu(), "canCtxu は side と ctxu の両方");
    }
}
