import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import io.github.kobaaiapps.waai.NewConvLogic;
import io.github.kobaaiapps.waai.NewConvLogic.DirEntry;
import io.github.kobaaiapps.waai.NewConvLogic.Preset;
import io.github.kobaaiapps.waai.NewConvLogic.ResolvedOpts;
import io.github.kobaaiapps.waai.core.Conv;

public final class NewConvTest {
    public static void main(String[] args) {
        testSkins();
        testPresetsRoundTripAndCorruption();
        testDirsFilterAndSort();
        testResolveOptsAndModelChange();
        testPermsOnlyAskAndPlan();
        testErrorTexts();
        testAntigravityModesAndOrchestra();
        System.out.println("NewConvTest ok (7 suites)");
    }

    private static void eq(Object a, Object b, String msg) {
        if (a == null ? b != null : !a.equals(b)) {
            throw new AssertionError(msg + ": expected=" + b + " actual=" + a);
        }
    }

    private static void ok(boolean cond, String msg) {
        if (!cond) throw new AssertionError(msg);
    }

    private static void testSkins() {
        eq(NewConvLogic.skinLabel(NewConvLogic.SKIN_CLASSIC_RETRO), "クラシックレトロ", "skin 0");
        eq(NewConvLogic.skinLabel(NewConvLogic.SKIN_FLAT_WARM), "フラット暖色", "skin 1");
        eq(NewConvLogic.skinLabel(NewConvLogic.SKIN_CLASSIC_WARM), "クラシック暖色", "skin 2");
        eq(NewConvLogic.nextSkin(0), 1, "next 0");
        eq(NewConvLogic.nextSkin(1), 2, "next 1");
        eq(NewConvLogic.nextSkin(2), 0, "next 2");
        eq(NewConvLogic.normSkin(99), 0, "norm 99");
    }

    private static void testPresetsRoundTripAndCorruption() {
        List<Preset> list = new ArrayList<>();
        list.add(new Preset("p1", "経理\t作業", "ccli", "C:/Users/user/keiri", "sonnet", "high", "ask"));
        list.add(new Preset("p2", "加工\\段取り", "xcli", "D:/加工/段取り表", null, null, "plan"));
        String encoded = NewConvLogic.encodePresets(list);
        List<Preset> decoded = NewConvLogic.decodePresets(encoded + "\nbad_line_without_tabs\n\tp3\t\tccli\t/\tm\te\tbadperm");
        eq(decoded.size(), 2, "preset size");
        eq(decoded.get(0).name, "経理\t作業", "escaped tab");
        eq(decoded.get(0).model, "sonnet", "model");
        eq(decoded.get(0).effort, "high", "effort");
        eq(decoded.get(0).perm, "ask", "perm ask");
        eq(decoded.get(1).name, "加工\\段取り", "escaped backslash");
        eq(decoded.get(1).model, null, "null model");
        eq(decoded.get(1).perm, "plan", "perm plan");
    }

    private static void testDirsFilterAndSort() {
        List<String[]> raw = Arrays.asList(
                new String[]{"my-tools", "C:/Users/user/my-tools"},
                new String[]{"keiri", "C:/Users/user/keiri"},
                new String[]{"claude-memory", "C:/Users/user/claude-memory"},
                new String[]{"my-site", "C:/Users/user/my-site"}
        );
        Set<String> favs = new HashSet<>(Arrays.asList("C:/Users/user/keiri"));
        List<String> recent = NewConvLogic.bumpRecent(Arrays.asList("C:/Users/user/my-tools"), "C:/Users/user/claude-memory");
        List<DirEntry> sorted = NewConvLogic.filterAndSortDirs(raw, favs, recent, "");
        eq(sorted.size(), 4, "all 4 dirs");
        eq(sorted.get(0).path, "C:/Users/user/keiri", "favorite first");
        eq(sorted.get(1).path, "C:/Users/user/claude-memory", "most recent second");
        eq(sorted.get(2).path, "C:/Users/user/my-tools", "older recent third");
        eq(sorted.get(3).path, "C:/Users/user/my-site", "rest last");

        List<DirEntry> filtered = NewConvLogic.filterAndSortDirs(raw, favs, recent, "SITE");
        eq(filtered.size(), 1, "case-insensitive filter");
        eq(filtered.get(0).label, "my-site", "filtered label");
    }

    private static Conv.CliOpts makeOpts(String json) {
        String b64 = java.util.Base64.getUrlEncoder().withoutPadding()
                .encodeToString(json.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        return Conv.cliOpts("cli opts ccli " + b64);
    }

    private static Conv.CliOpts makeOptsKind(String kind, String json) {
        String b64 = java.util.Base64.getUrlEncoder().withoutPadding()
                .encodeToString(json.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        return Conv.cliOpts("cli opts " + kind + " " + b64);
    }

    private static void testResolveOptsAndModelChange() {
        // 表がまだ無い時 → 既定(null)のみ通る
        ResolvedOpts empty = NewConvLogic.resolveOpts(null, "opus", "high", "plan");
        eq(empty.model, null, "null opts model");
        eq(empty.effort, null, "null opts effort");
        eq(empty.perm, "ask", "null opts perm defaults to ask");

        Conv.CliOpts opts = makeOpts("{\"models\":["
                + "{\"id\":\"opus\",\"name\":\"Opus\",\"efforts\":[\"low\",\"medium\",\"high\",\"max\"],\"def_effort\":\"medium\"},"
                + "{\"id\":\"haiku\",\"name\":\"Haiku\",\"efforts\":[],\"def_effort\":null}"
                + "],\"def_model\":\"opus\",\"perms\":[\"ask\",\"plan\"]}");
        ok(opts != null, "opts parsed");

        // 有効な組み合わせ
        ResolvedOpts r1 = NewConvLogic.resolveOpts(opts, "opus", "max", "plan");
        eq(r1.model, "opus", "opus kept");
        eq(r1.effort, "max", "max kept");
        eq(r1.perm, "plan", "plan kept");

        // モデルを haiku（effort 無し）に替えたら effort が null（既定）に戻る
        ResolvedOpts r2 = NewConvLogic.resolveOpts(opts, "haiku", "max", "ask");
        eq(r2.model, "haiku", "haiku kept");
        eq(r2.effort, null, "invalid effort reset to null");
        eq(r2.perm, "ask", "ask kept");

        // 表に無いモデルは既定(null)へ
        ResolvedOpts r3 = NewConvLogic.resolveOpts(opts, "unknown", "high", "ask");
        eq(r3.model, null, "unknown model reset");
        eq(r3.effort, "high", "effort valid for default opus");
    }

    private static void testPermsOnlyAskAndPlan() {
        Conv.CliOpts opts = makeOpts("{\"models\":[{\"id\":\"sonnet\",\"name\":\"Sonnet\",\"efforts\":[\"medium\"],\"def_effort\":\"medium\"}],\"def_model\":\"sonnet\",\"perms\":[\"ask\",\"acceptEdits\",\"bypassPermissions\",\"plan\"]}");
        List<String> perms = NewConvLogic.allowedPerms(opts);
        eq(perms, Arrays.asList("plan", "ask"), "only ask and plan allowed");

        ResolvedOpts r = NewConvLogic.resolveOpts(opts, "sonnet", "medium", "bypassPermissions");
        eq(r.perm, "ask", "unsafe perm rejected back to ask");
        eq(NewConvLogic.permLabel("ask"), "毎回聞く", "ask label");
        eq(NewConvLogic.permLabel("plan"), "計画だけ", "plan label");
    }

    /** Antigravity の表（モデル・強さ・ask/edits/auto/plan）とオーケストラ。 */
    private static void testAntigravityModesAndOrchestra() {
        Conv.CliOpts g = makeOptsKind("gcli", "{\"models\":[{\"id\":\"gemini-3-pro\",\"name\":\"Gemini 3 Pro\",\"efforts\":[\"low\",\"high\"],\"def_effort\":\"low\"},"
                + "{\"id\":\"flash\",\"name\":\"Flash\",\"efforts\":[]}],\"def_model\":\"gemini-3-pro\",\"perms\":[\"plan\",\"auto\",\"edits\",\"ask\",\"yolo\"]}");   // edits・知らない型は出さない・auto は表にある時だけ出す
        eq(g.kind, "gcli", "gcli の表");
        eq(NewConvLogic.allowedPerms(g), Arrays.asList("plan", "ask", "auto"), "出すのは plan・ask・auto（表の並びに関わらずこの順・edits は表に来ても出さない）");
        eq(NewConvLogic.resolveOpts(g, "flash", null, "auto").perm, "auto", "auto が表にあれば選べる（1.87）");
        eq(NewConvLogic.resolveOpts(g, "flash", null, "edits").perm, "ask", "edits は選べない（毎回聞くへ）");
        eq(NewConvLogic.resolveOpts(g, "flash", null, "plan").perm, "plan", "plan は選べる");
        eq(NewConvLogic.resolveOpts(g, "flash", null, "yolo").perm, "ask", "知らない型は毎回聞くへ");
        eq(NewConvLogic.resolveOpts(g, "gemini-3-pro", "high", null).effort, "high", "強さを選べる");
        eq(NewConvLogic.resolveOpts(g, "flash", "high", "ask").effort, null, "モデルに無い強さは既定へ");
        // Claude の表は今まで通り ask・plan だけ（edits・auto は表に無い）
        eq(NewConvLogic.allowedPerms(makeOpts("{\"models\":[],\"perms\":[\"ask\",\"plan\"]}")), Arrays.asList("plan", "ask"), "auto の無い表は plan・ask（auto を出さない）");
        eq(NewConvLogic.allowedPerms(makeOpts("{\"models\":[],\"perms\":[\"ask\",\"auto\"]}")), Arrays.asList("ask", "auto"), "Codex の表（ask・auto）");
        eq(NewConvLogic.allowedPerms(null), Arrays.asList("ask"), "表が無い間は ask だけ（auto を出さない）");
        eq(NewConvLogic.resolveOpts(null, null, null, "auto").perm, "ask", "表が無い間に auto は選べない");
        eq(NewConvLogic.resolveOpts(makeOpts("{\"models\":[],\"perms\":[\"ask\",\"plan\"]}"), null, null, "auto").perm, "ask", "表に無い auto は選べない");
        eq(NewConvLogic.permLabel("auto"), "自動", "auto の字");
        eq(NewConvLogic.permNote("ask", "ccli"), null, "auto 以外は一言を出さない");
        eq(NewConvLogic.permNote("auto", "ccli"), "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます", "Claude の一言");
        eq(NewConvLogic.permNote("auto", "xcli"), "作業場所の中は聞かずに進みます。外・ネットは聞きます", "Codex の一言");
        eq(NewConvLogic.permNote("auto", "gcli"), "編集と安全な命令は聞かずに進み、元に戻せない物は聞きます", "Antigravity の一言");
        ok(!NewConvLogic.permNote("auto", "zzz").contains("規則"), "知らない AI には中身を言い切らない");
        // プリセットは ask・auto・plan（auto も保存する）・知らない型は ask
        List<Preset> l = new ArrayList<>();
        l.add(new Preset("p1", "Antigravity", "gcli", "C:/w", "flash", null, "plan"));
        l.add(new Preset("p2", "全部", "gcli", "C:/w", null, null, "auto"));
        List<Preset> back = NewConvLogic.decodePresets(NewConvLogic.encodePresets(l));
        eq(back.get(0).perm, "plan", "プリセット plan");
        eq(back.get(1).perm, "auto", "プリセットの auto は保存する（12/20）");
        // 使う時に、その AI・その時の表に auto が無ければ毎回聞くへ落とし、知らせる（広い方へは寄せない）
        Conv.CliOpts cu = makeOpts("{\"models\":[],\"perms\":[\"ask\",\"plan\"]}");
        NewConvLogic.ResolvedOpts down = NewConvLogic.resolveOpts(cu, null, null, back.get(1).perm);
        eq(down.perm, "ask", "表に auto が無ければ毎回聞くへ");
        eq(NewConvLogic.presetPermNote(back.get(1), down), "この AI・今の PC では自動が使えないので毎回聞くにしました", "落とした知らせ");
        Conv.CliOpts ca = makeOpts("{\"models\":[],\"perms\":[\"ask\",\"auto\"]}");
        NewConvLogic.ResolvedOpts keep = NewConvLogic.resolveOpts(ca, null, null, back.get(1).perm);
        eq(keep.perm, "auto", "表に auto があればそのまま");
        eq(NewConvLogic.presetPermNote(back.get(1), keep), null, "落ちていなければ知らせない");
        eq(NewConvLogic.presetPermNote(back.get(0), NewConvLogic.resolveOpts(cu, null, null, "plan")), null, "plan のプリセットは知らせない");
        eq(NewConvLogic.noAutoNote(cu), "この AI には自動がありません", "auto の無い種類は選びの下に一言");
        eq(NewConvLogic.noAutoNote(ca), null, "auto のある種類は出さない");
        eq(NewConvLogic.noAutoNote(null), null, "表が来る前は出さない");
        eq(Conv.anewNote("deelev", "ccli"), "管理者の権限を外して起こせなかったので、自動では始めませんでした", "deelev の断り");
        eq(new Preset("x", "n", "gcli", "", null, null, "yolo").perm, "ask", "知らない型は ask");
        // オーケストラ
        eq(NewConvLogic.withOrch(null, "はじめ"), "はじめ", "なし＝そのまま");
        eq(NewConvLogic.withOrch("boost", "はじめ"), "/boost はじめ", "Boost");
        eq(NewConvLogic.withOrch("swarm", "はじめ"), "/swarm はじめ", "Swarm");
        eq(NewConvLogic.withOrch("zzz", "はじめ"), "はじめ", "知らない値はなし");
        eq(NewConvLogic.orchNorm("boost"), "boost", "boost");
        eq(NewConvLogic.orchNorm("x"), null, "x");
        ok(NewConvLogic.orchNeedsText("boost", "") && NewConvLogic.orchNeedsText("swarm", "  ") && NewConvLogic.orchNeedsText("boost", null),
                "1.89.14: オーケストラを選んで文が空なら始めない（ファイルだけでも）");
        ok(!NewConvLogic.orchNeedsText("boost", "調べて") && !NewConvLogic.orchNeedsText(null, "") && !NewConvLogic.orchNeedsText("x", ""),
                "文がある・なしを選んでいる時は止めない");
        eq(NewConvLogic.orchLabel(null), "なし", "なし");
        eq(NewConvLogic.orchLabel("swarm"), "Swarm（枠を多く使う）", "Swarm の字");
        ok(NewConvLogic.orchKind("gcli") && !NewConvLogic.orchKind("ccli") && !NewConvLogic.orchKind("xcli"), "オーケストラは Antigravity CLI だけ");
        String line = Conv.cliNew2Line("gcli", "C:/w", "flash", null, "plan", NewConvLogic.withOrch("swarm", "はじめ"));
        ok(line != null && line.startsWith("cli new2 gcli "), "オーケストラ付きの最初の文も cli new2 で送れる");
    }

    private static void testErrorTexts() {
        eq(NewConvLogic.errorText("badopt", "ccli"), "選んだモデルかエフォートがこの PC で使えません。一覧を更新しました", "badopt");
        eq(NewConvLogic.errorText("nodir", "ccli"), "このフォルダは使えません", "nodir");
        eq(NewConvLogic.errorText("busy", "ccli"), Conv.anewNote("busy", "ccli"), "busy preserved");
    }
}
