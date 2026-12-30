import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.TimeZone;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;

import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.Dim;
import io.github.kobaaiapps.waai.core.Face;
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Model;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.When;
import io.github.kobaaiapps.waai.core.Words;

/**
 * 字の表（core/Msg・MsgList・MsgConv・MsgSet・MsgMisc・PC 版の i18n/table.rs と同じ決め）の試験。
 * 全キーに日本語と English・穴（{名前}）が揃う・English に日本語の字が無い・ソースの Msg.t／Msg.n のキーが全部表にある・
 * 日本語へ戻すと今の字・日付の English（When）・言葉の選び・書体の選び（Face）。引数 1 つ目に android-remote の道を取る（ソースを読む）。
 */
public class MsgTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static final Pattern JA = Pattern.compile("[\\u3040-\\u30ff\\u4e00-\\u9fff\\uff00-\\uffef\\u3000-\\u303f]");
    static final Pattern HOLE = Pattern.compile("\\{([A-Za-z_][A-Za-z0-9_]*)\\}");
    /** English にも日本語の字があってよいキー（言葉の名前そのもの・書体の見本）。 */
    static final Set<String> EN_JA_OK = new HashSet<>(java.util.Arrays.asList("lang.ja", "face.sample"));

    static Set<String> holes(String s) {
        Set<String> out = new HashSet<>();
        Matcher m = HOLE.matcher(s);
        while (m.find()) out.add(m.group(1));
        return out;
    }

    static boolean hasJa(String s) {
        return s != null && JA.matcher(s).find();
    }

    public static void main(String[] a) throws Exception {
        Msg.force(false);
        // ---- 表の形
        List<String> order = Msg.order();
        ok(order.size() > 200, "表に字がある: " + order.size());
        Set<String> seen = new HashSet<>();
        for (String k : order) ok(seen.add(k), "キーが重ならない: " + k);
        for (String k : Msg.keys()) {
            String ja = Msg.ja(k), en = Msg.en(k);
            ok(Pattern.matches("[a-z0-9_]+(\\.[a-z0-9_]+)+", k), "キーの形: " + k);
            ok(ja != null && !ja.isEmpty(), "日本語がある: " + k);
            ok(en != null && !en.isEmpty(), "English がある: " + k);
            ok(holes(ja).equals(holes(en)), "穴が揃う: " + k + " " + holes(ja) + " vs " + holes(en));
            if (!EN_JA_OK.contains(k)) ok(!hasJa(en), "English に日本語の字が無い: " + k + " = " + en);
            ok(hasJa(ja) || ja.matches("[A-Za-z0-9 .:/{}+%\\-]+") || k.startsWith("agent.") || k.startsWith("skin."), "日本語の欄に日本語がある（取り違えない）: " + k + " = " + ja);
            if (k.endsWith(".one")) ok(Msg.keys().contains(k.substring(0, k.length() - 4)), ".one の元がある: " + k);
        }
        // ---- 言葉の選び
        Msg.setMode("system", "ja");
        ok(!Msg.isEn(), "端末が日本語＝日本語");
        Msg.setMode("system", "en");
        ok(Msg.isEn(), "端末が English＝English");
        Msg.setMode("system", null);
        ok(Msg.isEn(), "端末の言語が分からない＝English");
        Msg.setMode("ja", "en");
        ok(!Msg.isEn(), "日本語を選べば端末が English でも日本語");
        Msg.setMode("en", "ja");
        ok(Msg.isEn(), "English を選べば端末が日本語でも English");
        Msg.setMode("zz", "ja");
        eq("system", Msg.mode(), "知らない選びは端末に合わせる");
        Msg.force(false);
        eq("PC「加工」を登録しました（USB）", Msg.t("usb.added.title", "pc", "加工"), "日本語（穴を入れる）");
        Msg.force(true);
        eq("PC “加工” registered (USB)", Msg.t("usb.added.title", "pc", "加工"), "English（穴を入れる）");
        eq("no.such.key", Msg.t("no.such.key"), "無いキーはキーのまま");
        // ---- 選び肢の配列は日本語へ戻すと元の字（今の字で通る）
        Msg.force(false);
        eq("要対応", ConvSections.NAMES[0], "選び肢（日本語）");
        eq("2分", Dim.NAMES[3], "選び肢（日本語）");
        eq("プロジェクト別", ListGroup.GROUP_LABELS[4], "選び肢（日本語）");
        Msg.force(true);
        eq("Needs attention", ConvSections.NAMES[0], "選び肢（English）");
        eq("2 min", Dim.NAMES[3], "選び肢（English）");
        eq("By project", ListGroup.GROUP_LABELS[4], "選び肢（English）");
        eq("Allow", Words.ALLOW(), "共通の言葉（English）");
        eq("Max", Words.EFFORT_NAMES[4], "エフォート（English）");
        eq("Allow for this chat", Words.perm("allow_session"), "許可の答えの字（English）");
        Msg.force(false);
        eq("要対応", ConvSections.NAMES[0], "日本語へ戻すと元の字");
        eq("プロジェクト別", ListGroup.GROUP_LABELS[4], "日本語へ戻すと元の字");
        eq("許可", Words.ALLOW(), "日本語へ戻すと元の字");
        eq("最大", Words.EFFORT_NAMES[4], "日本語へ戻すと元の字");
        eq("この会話の間は許可", Words.perm("allow_session"), "許可の答えの字（日本語）");
        eq("今回だけ許可", Words.perm("allow_once"), "許可の答えの字（日本語）");
        // ---- 日付・時刻（English は Yesterday・Dec 8・Thu・1 minute ago / 2 minutes ago・in 3 days）
        TimeZone jst = TimeZone.getTimeZone("Asia/Tokyo");
        long noon = java.time.ZonedDateTime.of(2026, 12, 10, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();
        Msg.force(false);
        eq("今", When.ago(noon, noon), "ja 今");
        eq("1 分前", When.ago(noon - 60000, noon), "ja 1 分前");
        eq("2 分前", When.ago(noon - 120000, noon), "ja 2 分前");
        eq("3 時間前", When.ago(noon - 3 * 3600000L, noon), "ja 3 時間前");
        eq("2 日前", When.ago(noon - 2 * 86400000L, noon), "ja 2 日前");
        eq("59 分前", When.agoMin(noon - 59 * 60000L, noon), "ja 返事の札は分だけ");
        eq("12/8 12:00", When.stamp(noon - 2 * 86400000L, noon, jst), "ja 日付");
        eq("昨日 12:00", When.stamp(noon - 86400000L, noon, jst), "ja 昨日");
        eq("11:57", When.stamp(noon - 3 * 60000L, noon, jst), "ja 今日");
        eq("最終接続 11:57", When.seen(noon - 3 * 60000L, noon, jst), "ja 最終接続");
        eq("最終接続 12/8 12:00", When.seen(noon - 2 * 86400000L, noon, jst), "ja 最終接続 日付");
        eq("未接続", When.seen(0, noon, jst), "ja 未接続");
        eq("2026/12/10 12:00", When.full(noon, jst), "ja 作った時刻");
        eq("4時間17分後に戻る", When.reset(noon + (4 * 60 + 17) * 60000L, noon, jst), "ja 戻る");
        eq("5分後に戻る", When.reset(noon + 5 * 60000L, noon, jst), "ja 戻る 分");
        eq("12/12(土) 12:00 に戻る", When.reset(noon + 2 * 86400000L, noon, jst), "ja 戻る 日付");
        eq("戻った", When.reset(noon - 1, noon, jst), "ja 戻った");
        eq(null, When.reset(0, noon, jst), "ja 戻る時刻なし");
        eq("3日後", When.until(noon, noon + 3 * 86400000L), "ja 3日後");
        eq("まもなく", When.until(noon, noon), "ja まもなく");
        eq("9:05:03", When.clockSec(java.time.ZonedDateTime.of(2026, 12, 10, 9, 5, 3, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli(), jst), "診断の時刻");
        Msg.force(true);
        eq("just now", When.ago(noon, noon), "en just now");
        eq("1 minute ago", When.ago(noon - 60000, noon), "en 1 minute ago");
        eq("2 minutes ago", When.ago(noon - 120000, noon), "en 2 minutes ago");
        eq("1 hour ago", When.ago(noon - 3600000L, noon), "en 1 hour ago");
        eq("3 hours ago", When.ago(noon - 3 * 3600000L, noon), "en 3 hours ago");
        eq("2 days ago", When.ago(noon - 2 * 86400000L, noon), "en 2 days ago");
        eq("Dec 8, 12:00", When.stamp(noon - 2 * 86400000L, noon, jst), "en Dec 8");
        eq("Yesterday 12:00", When.stamp(noon - 86400000L, noon, jst), "en Yesterday");
        eq("11:57", When.stamp(noon - 3 * 60000L, noon, jst), "en 今日は時計だけ");
        eq("Last connected 11:57", When.seen(noon - 3 * 60000L, noon, jst), "en Last connected");
        eq("Last connected Dec 8, 12:00", When.seen(noon - 2 * 86400000L, noon, jst), "en Last connected 日付");
        eq("Not connected yet", When.seen(0, noon, jst), "en Not connected yet");
        eq("Thu, Dec 10, 2026, 12:00", When.full(noon, jst), "en 曜日つき");
        eq("Thu", When.weekday(java.util.Calendar.THURSDAY), "en Thu");
        eq("in 3 days", When.until(noon, noon + 3 * 86400000L), "en in 3 days");
        eq("in 1 day", When.until(noon, noon + 86400000L), "en in 1 day");
        eq("in 2 minutes", When.until(noon, noon + 2 * 60000L), "en in 2 minutes");
        eq("in 1 minute", When.until(noon, noon + 60000L), "en in 1 minute");
        eq("resets in 4 h 17 min", When.reset(noon + (4 * 60 + 17) * 60000L, noon, jst), "en resets in");
        eq("resets in 1 minute", When.reset(noon + 60000L, noon, jst), "en resets in 1 minute");
        eq("resets Sat, Dec 12, 12:00", When.reset(noon + 2 * 86400000L, noon, jst), "en resets at");
        eq("reset", When.reset(noon - 1, noon, jst), "en reset");
        for (long ms : new long[] {noon, noon - 1000, noon - 60000, noon - 90000000L, noon - 8 * 86400000L}) {
            ok(!hasJa(When.ago(ms, noon)), "en ago に日本語が無い");
            ok(!hasJa(When.agoMin(ms, noon)), "en agoMin に日本語が無い");
            ok(!hasJa(When.stamp(ms, noon, jst)), "en stamp に日本語が無い");
            ok(!hasJa(When.seen(ms, noon, jst)), "en seen に日本語が無い");
            ok(!hasJa(When.full(ms, jst)), "en full に日本語が無い");
            ok(!hasJa(When.until(noon, ms)), "en until に日本語が無い");
            ok(!hasJa(When.reset(ms + 100000000L, noon, jst)), "en reset に日本語が無い");
            ok(!hasJa(When.monthDayTime(ms, jst)), "en monthDayTime に日本語が無い");
        }
        // 使用量の枠の名前（Model）
        eq("Weekly", Model.winName("Weekly · all models"), "en Weekly");
        eq("Weekly Fable", Model.winName("Weekly · Fable"), "en Weekly Fable");
        eq("5-hour", Model.winName("5-hour limit"), "en 5-hour");
        eq("Daily", Model.winName("Daily"), "en Daily");
        eq("Monthly pool", Model.winName("Monthly pool"), "知らない名前はそのまま");
        // サーバーが日本語で送る枠の名前も English では訳す
        eq("Weekly", Model.winName("週"), "en 週");
        eq("5-hour", Model.winName("5時間"), "en 5時間");
        eq("Gemini Weekly", Model.winName("Gemini 週"), "en Gemini 週");
        eq("Opus (Weekly)", Model.winName("Opus（週）"), "en Opus（週）");
        eq("External 5-hour", Model.winName("外部 5時間"), "en 外部 5時間");
        eq("7-day 12k/~500k", Model.winName("7日間 1.2万/約50万"), "en 見積もりの枠");
        eq("5-hour 1.5M/~2B", Model.winName("5時間 150万/約20億"), "en 万・億");
        eq("Gemini 5-hour (as of 12/20 08:30)", Model.jaWinEn("Gemini 5時間（12/20 08:30 時点）"), "en 時点");
        eq("Weekly", Model.jaWinEn(Model.codexWinName("Codex・週")), "en Codex・週");
        eq("3-hour", Model.jaWinEn(Model.codexWinName("Codex・3 時間")), "en Codex・N 時間");
        for (String l : new String[] {"週", "Codex・週", "Gemini 5時間", "Claude/GPT 週", "Opus（週）", "Sonnet（週）", "外部 週", "7日間 3千/約1億", "Gemini 週（12/20 08:30 時点）"})
            ok(!hasJa(Model.jaWinEn(Model.winName(l))), "en 枠の名前に日本語が残らない: " + l);
        Msg.force(false);
        eq("Opus（週）", Model.winName("Opus（週）"), "ja はそのまま");
        eq("7日間 1.2万/約50万", Model.winName("7日間 1.2万/約50万"), "ja 見積もりはそのまま");
        eq("Gemini 週（12/20 08:30 時点）", Model.jaWinEn("Gemini 週（12/20 08:30 時点）"), "ja 時点はそのまま");
        eq("週", Model.winName("Weekly · all models"), "ja 週");
        eq("週 Fable", Model.winName("Weekly · Fable"), "ja 週 Fable");
        eq("5時間", Model.winName("5-hour limit"), "ja 5時間");
        // ---- ツールの束の見出し・長い訳の関数は English にして日本語の字が残らない（日本語は前と同じ字＝ToolRunTest など）
        Msg.force(true);
        java.util.List<io.github.kobaaiapps.waai.core.ToolRun.Call> toolCalls = java.util.Arrays.asList(
                new io.github.kobaaiapps.waai.core.ToolRun.Call("Read", "a"), new io.github.kobaaiapps.waai.core.ToolRun.Call("Read", "b"),
                new io.github.kobaaiapps.waai.core.ToolRun.Call("Edit", "a"), new io.github.kobaaiapps.waai.core.ToolRun.Call("Read", "c"));
        eq("Read 3 files, edited 1 file", io.github.kobaaiapps.waai.core.ToolRun.heading(toolCalls, false), "en 束の見出し（済み）");
        eq("Read 3 files, editing 1 file", io.github.kobaaiapps.waai.core.ToolRun.heading(toolCalls, true), "en 束の見出し（動いている）");
        eq("Updated the plan", io.github.kobaaiapps.waai.core.ToolRun.heading(java.util.Arrays.asList(new io.github.kobaaiapps.waai.core.ToolRun.Call("TodoWrite", "")), false), "en 計画 1 回");
        eq("Delete", io.github.kobaaiapps.waai.core.ToolRun.verb("delete"), "en 動詞");
        eq("Read…: x", io.github.kobaaiapps.waai.core.ToolRun.latest(java.util.Arrays.asList(new io.github.kobaaiapps.waai.core.ToolRun.Call("Read", "x"))), "en 動いている束の横");
        for (String cat : new String[] {"read", "search", "list", "run", "edit", "web", "agent", "plan", "mcp", "other"}) {
            for (String form : new String[] {"past", "prog"}) {
                ok(Msg.keys().contains("tool.s_" + cat + "_" + form), "束の文のキー tool.s_" + cat + "_" + form);
                ok(Msg.keys().contains("tool.s_" + cat + "_" + form + ".one"), "単数のキー tool.s_" + cat + "_" + form + ".one");
            }
        }
        String[] words = {"ok", "maybe", "stop", "ro", "newline", "unsafe", "unknown", "nohint", "busy", "gone", "running", "noadd", "deelev", "fail", "none", "slow", "untrusted", "copy", "nodir", "error", "zz"};
        for (String w : words) {
            ok(!hasJa(io.github.kobaaiapps.waai.core.Conv.cliSayNote(w, "x")), "en cliSayNote " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Conv.sayNote(w, false, null)), "en sayNote " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Choice.say(w, "x")), "en Choice.say " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Reply.hintSay(w)), "en hintSay " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Files.say(w)), "en Files.say " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Objs.errNote(w)), "en errNote " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Fwd.note(w, "t")), "en Fwd.note " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Arch.wordText(w, "arch")) && !hasJa(io.github.kobaaiapps.waai.core.Arch.wordText(w, "delall")), "en Arch.wordText " + w);
            ok(!hasJa(io.github.kobaaiapps.waai.core.Proj.wordText(w)), "en Proj.wordText " + w);
        }
        ok(!hasJa(io.github.kobaaiapps.waai.core.Fwd.TOO_LONG()) && !hasJa(io.github.kobaaiapps.waai.core.Proj.NAME_LONG()), "en 長い字の関数");
        ok(!hasJa(io.github.kobaaiapps.waai.core.ComposerText.BUSY_HINT()) && !hasJa(io.github.kobaaiapps.waai.core.ComposerGate.OFFLINE()), "en 入力欄の字");
        ok(!hasJa(io.github.kobaaiapps.waai.core.StatusLine.urgentText(3)) && !hasJa(io.github.kobaaiapps.waai.core.Offline.hiddenText(3)), "en 下の帯・オフライン");
        Msg.force(false);
        eq("ファイルを 3 件読み、1 件を編集しました", io.github.kobaaiapps.waai.core.ToolRun.heading(toolCalls, false), "ja 束の見出し（前と同じ）");
        // ---- 書体の選び（Face）
        eq("", Face.normalize(null), "未選択＝標準");
        eq("", Face.normalize("zzz"), "知らない値＝標準");
        eq("klee", Face.normalize("klee"), "klee");
        eq("kaisei", Face.normalize("kaisei"), "kaisei");
        eq("file:A.ttf", Face.normalize("file:A.ttf"), "ファイル");
        eq("", Face.normalize("file:../x.ttf"), "道は通さない");
        eq("", Face.normalize("file:a.exe"), "拡張子が違う＝標準");
        eq(0, Face.index(""), "index 標準");
        eq(2, Face.index("klee"), "index klee");
        eq(3, Face.index("kaisei"), "index kaisei");
        eq(4, Face.index("file:My Font.otf"), "index ファイル");
        eq("device", Face.normalize("device"), "端末の書体");
        eq(1, Face.index("device"), "index 端末の書体");
        ok(Face.isDevice("device") && !Face.isDevice("") && !Face.isDevice("klee"), "isDevice");
        eq(null, Face.asset("device"), "端末の書体は asset なし");
        ok(Face.migrateFromTheme(0, "") && Face.migrateFromTheme(0, "zzz"), "旧『標準（端末書体）』で書体が標準＝端末の書体へ移す");
        ok(!Face.migrateFromTheme(0, "klee") && !Face.migrateFromTheme(1, "") && !Face.migrateFromTheme(2, "") && !Face.migrateFromTheme(0, "device"), "書体を選んでいる人・UD の人は移さない");
        eq("fonts/KleeOne-Regular.ttf", Face.asset("klee"), "asset klee");
        eq("fonts/KaiseiOpti-Regular.ttf", Face.asset("kaisei"), "asset kaisei");
        eq(null, Face.asset(""), "標準は asset なし");
        eq("My Font.ttf", Face.fileName("file:My Font.ttf"), "ファイル名");
        eq("A.ttf", Face.safeName("A.ttf"), "安全な名前");
        eq("a_b.otf", Face.safeName("a:b.otf"), "禁止の字は _");
        eq("evil.ttf", Face.safeName("C:\\fonts\\evil.ttf"), "道は落とす");
        eq("x.ttf", Face.safeName("../x.ttf"), "上へは行かない");
        eq(null, Face.safeName("readme.txt"), "拡張子が違う");
        eq(null, Face.safeName(null), "null");
        String longName = new String(new char[200]).replace('\0', 'あ') + ".ttf";
        ok(Face.safeName(longName).length() <= 80, "長い名前は切る");
        ok(Face.safeName(longName).endsWith(".ttf"), "切っても拡張子は残る");
        ok(!Face.okFileName("a/b.ttf") && !Face.okFileName(".hidden.ttf") && Face.okFileName("楷書.TTF"), "名前の決まり");
        // 同梱の書体のファイル（assets）が本当にある（引数があれば）
        if (a.length > 0) {
            ok(Files.size(Paths.get(a[0], "assets", Face.ASSET_KLEE)) > 1_000_000, "Klee One が assets にある");
            ok(Files.size(Paths.get(a[0], "assets", Face.ASSET_KAISEI)) > 1_000_000, "Kaisei Opti が assets にある");
            ok(Files.size(Paths.get(a[0], "assets", "fonts", "OFL-KleeOne.txt")) > 1000, "Klee One の OFL の全文がある");
            ok(Files.size(Paths.get(a[0], "assets", "fonts", "OFL-KaiseiOpti.txt")) > 1000, "Kaisei Opti の OFL の全文がある");
        }
        // ---- ソースの Msg.t／Msg.n のキーが全部表にある（引数 1 つ目＝android-remote の道）
        if (a.length > 0) {
            Path src = Paths.get(a[0], "src");
            Pattern call = Pattern.compile("Msg\\.[tn]\\(\\s*\"([a-z0-9_.]+)\"\\s*[,)]");
            Pattern lit = Pattern.compile("\"([a-z0-9_]+(?:\\.[a-z0-9_]+)+)\"");
            Set<String> missing = new HashSet<>();
            int calls = 0;
            Set<String> used = new HashSet<>();
            List<Path> files = new ArrayList<>();
            try (Stream<Path> w = Files.walk(src)) {
                w.filter(x -> x.toString().endsWith(".java")).forEach(files::add);
            }
            for (Path p : files) {
                String s = new String(Files.readAllBytes(p), StandardCharsets.UTF_8);
                Matcher m = call.matcher(s);
                while (m.find()) {
                    calls++;
                    used.add(m.group(1));
                    if (!Msg.keys().contains(m.group(1))) missing.add(p.getFileName() + ":" + m.group(1));
                }
                if (p.getFileName().toString().equals("Names.java")) {
                    Matcher l = lit.matcher(s);
                    while (l.find()) {
                        used.add(l.group(1));
                        if (!Msg.keys().contains(l.group(1))) missing.add("Names.java:" + l.group(1));
                    }
                }
            }
            ok(calls > 100, "ソースに字の表の呼びがある: " + calls);
            ok(missing.isEmpty(), "表に無いキー: " + missing);
            int unused = 0;
            for (String k : Msg.keys()) if (!used.contains(k) && !used.contains(k.replaceAll("\\.one$", ""))) unused++;
            System.out.println("MsgTest: 表のキー " + Msg.keys().size() + "・ソースの呼び " + calls + "・直に引かれていないキー " + unused);
        }
        // ---- 段3: 画面の字に日本語が残っていない（PC 版の app/tests/i18n_keys.rs の japanese_literals と同じ考え）
        if (a.length > 0) {
            int left = jaLiterals(Paths.get(a[0], "src"));
            System.out.println("MsgTest: 日本語が残る文字列 " + left + "（除外は ALLOWED に理由つき）");
        }
        Msg.force(false);
        System.out.println("MsgTest ok " + n);
    }

    // ================================================================ 段3
    //
    // ソース（android-remote/src の本体）の文字列のうち、ひらがな・カタカナ・漢字を含む物は、画面に出る字なら表（Msg.t("キー")）に寄っているはず。
    // 残る物は下の ALLOWED に理由つきで書く（書いていない物が 1 つでもあれば落ちる）。
    // 数えない物: コメント／記録（logcat）へ出す文（Log.i・Log.w の文の中）／句読点・記号だけの区切り（かな・漢字を含まない物）／字の表の class（MsgList 等）。

    /** ひらがな・カタカナ（中黒「・」は記号なので除く）・漢字・半角カナ（PC 版と同じ）。 */
    static boolean isJapanese(char c) {
        return c >= 0x3041 && c <= 0x30fa || c >= 0x30fc && c <= 0x30ff || c >= 0x3400 && c <= 0x9fff || c >= 0xff66 && c <= 0xff9f;
    }

    /** 日本語が残っていてよい行（ファイル名・その行に含まれる字・理由）。字が空なら、そのファイルの全部。 */
    static final String[][] ALLOWED = {
        // ---- 選び肢の配列の日本語の既定（Names.refresh が言葉に合わせて中身を書き換える・表も同じ字を持つ＝上の「日本語へ戻すと元の字」の試験）
        {"ListGroup.java", "_LABELS = {", "選び肢の配列の日本語の既定（Names.refresh が言葉に合わせて書き換える）"},
        {"Reply.java", "AFTER_NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Screen.java", "_NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"SkinTable.java", "NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Touch.java", "NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"CliAll.java", "NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Conv.java", "AGENT_NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"ConvSections.java", "NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Dim.java", "NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Words.java", "EFFORT_NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        {"Edge.java", "GRAB_NAMES = {", "選び肢の配列の日本語の既定（Names.refresh が書き換える）"},
        // ---- 日本語の時だけ通る道・日本語の表
        {"ToolRun.java", "", "日本語の見出しの組み立て（English は同じ関数の先で表の tool.s_* から組む＝この道は日本語の時だけ通る・MsgTest の English の試験）"},
        {"When.java", "WEEK_JA", "日本語の時だけ使う曜日の表（English は WEEK_EN）"},
        // ---- 記録（logcat）・開発者向けの診断の字（画面に出ない）
        {"Find.java", "", "ネットワーク探索の「記録の言葉」（1 回の探しに 1 行・logcat へ出す）と出口の訳（記録へ）"},
        {"Edge.java", "decide(", "端スワイプの判定の理由（logcat の remote-edge へ出す）"},
        {"Edge.java", "append(", "端スワイプの判定の説明（logcat の remote-edge へ出す）"},
        {"Edge.java", "w2 = ", "端スワイプの判定の説明（logcat の remote-edge へ出す）"},
        {"Edge.java", "StringBuilder b = new StringBuilder(\"端 \")", "端スワイプの判定の説明（logcat の remote-edge へ出す）"},
        {"Hogp.java", "IllegalArgumentException", "Report Map の読みの例外の文（開発者向け・Windows へ見せる HID の表を作る時だけ・画面に出ない）"},
        {"GlVideo.java", "fail(", "GL の失敗の理由（logcat と、失敗した時に TextureView へ戻す判定 startsWith(\"作れない\") に使う＝画面に出ない）"},
        {"Screen.java", "String.format(java.util.Locale.ROOT,", "画面の受信の統計の 1 行（logcat へ出す）"},
        {"Screen.java", "\"・仕上げ %d 枚", "画面の受信の統計の 1 行（logcat へ出す）"},
        {"Screen.java", "\"画面: 毎秒", "画面の受信の統計の 1 行（logcat へ出す）"},
        {"AskCard.java", "tap(s,", "許可・質問のカードの押しの記録（logcat へ出す）"},
        {"BtHid.java", "adopt(d,", "BLE の相手を採る理由（logcat へ出す）"},
        {"BtHid.java", "respond(d,", "BLE の読みの記録（logcat へ出す）"},
        {"BtHid.java", "noteInterval(", "BLE の接続間隔の記録（logcat へ出す）"},
        {"BtHid.java", "requestHigh(", "BLE の接続間隔を上げる理由（logcat へ出す）"},
        {"BtHid.java", "finishVerify(", "BLE の照らしの理由（logcat へ出す）"},
        {"BtHid.java", "lostRelease(", "BLE の離す報告を捨てた理由（logcat へ出す）"},
        {"RemoteActivity.java", "syncConvOpen(", "会話の板の開け閉めを係へ伝え直した場所の名前（logcat へ出す）"},
        {"RemoteActivity.java", "String where = ", "返事の札を出した場所の説明（logcat へ出す）"},
        {"RemoteActivity.java", ": conv ? ", "返事の札を出した場所の説明（logcat へ出す）"},
        {"RemoteActivity.java", "fresh.conv == null", "返事の札を出した場所の説明（logcat へ出す）"},
        {"RemoteActivity.java", "String hl = ", "穴の帯の様子（logcat へ出す・替わった時だけ）"},
        {"RemoteService.java", "netChanged(", "網が替わった理由（logcat へ出す）"},
        {"RemoteService.java", "String ws = ", "見ている会話の札の様子（logcat へ出す）"},
        {"RemoteService.java", "return \"ネットワークが替わった\"", "網の道を結べない理由（logcat へ出す）"},
        {"RemoteService.java", "return \"経路を指定しない接続", "網の道を結べない理由（logcat へ出す）"},
        {"RemoteService.java", "0.0.0.0", "網の道を結べない理由（logcat へ出す）"},
        {"Layout.java", "return i.id +", "並びが画面に合うかの検査の理由（呼ぶ側は null かどうかだけ見る・試験が読む）"},
        {"Layout.java", "is.shown) return", "並びが画面に合うかの検査の理由（呼ぶ側は null かどうかだけ見る・試験が読む）"},
        {"Layout.java", "i.shown) return \"", "並びが画面に合うかの検査の理由（呼ぶ側は null かどうかだけ見る・試験が読む）"},
        {"Mates.java", "残した", "別のスマホの状態の 1 行の控え（toString・試験と記録用）"},
        // ---- データの一致・サーバーが返す字を読み分ける判定・AI へ送る字（訳さない）
        {"RemoteActivity.java", "\"日本語\"", "ターミナルの追加キー「日本語」の識別（ラベルは言葉の表の lang.ja＝言語の名前そのもの）"},
        {"RemoteActivity.java", "P_TEXT =", "⚙ の頁の識別（日本語のまま持つ・見出しは pageLabel が表から出す）"},
        {"RemoteActivity.java", "P_PCS =", "⚙ の頁の識別（日本語のまま持つ・見出しは pageLabel が表から出す）"},
        {"RemoteActivity.java", "P_HOWTO =", "⚙ の頁の識別（日本語のまま持つ・見出しは pageLabel が表から出す）"},
        {"RemoteActivity.java", "P_QR =", "⚙ の頁の識別（日本語のまま持つ・見出しは pageLabel が表から出す）"},
        {"RemoteActivity.java", "\"表示\".equals(name)", "テーマ変更後の復帰互換（古い頁の識別）"},
        {"RemoteActivity.java", "このアプリは最新です", "アップデート部品（android-common/update）が返す訳の語との一致"},
        {"RemoteActivity.java", "startsWith(\"作れない\")", "GlVideo の失敗の理由との一致（画面に出ない）"},
        {"Model.java", "", "受け口が返す使用量の枠の名前を読み分ける判定（画面には出ない）"},
        {"StatusLine.java", "", "受け口が返す使用量の枠の名前を読み分ける判定（画面には出ない）"},
        {"Addrs.java", "endsWith(\"の網\")", "組む時の既定（Defaults.LAN_NAMES）の名前の形を読む判定"},
        {"Conv.java", "ATTACH_HEAD", "会話へ送る文の頭（会話の中身・AI が読む＝Files.PREFIX と同じ）"},
        {"Conv.java", "ASK_NOTE_HEAD", "会話の中の札の見出しの頭（会話の中身・受け口が返す字と一致させる）"},
        {"Conv.java", "TITLE_TAIL", "会話の題の「＠略名」を外す正規表現（会話の題はデータ）"},
        {"Conv.java", "indexOf(", "会話へ送る文の頭が特別な字かの判定（全角の / @ ! # と見えない字）"},
        {"Files.java", "PREFIX", "会話へ送る文の頭（会話の中身・AI が読む）"},
        {"Sdp.java", "NAME =", "PC の Bluetooth の一覧に出るこの端末の名前（PC 側の登録と一致させる・変えると付け直しになる）"},
        {"SugStrip.java", "chip(\"あ\"", "高さを測るための見本の 1 字（画面に出ない）"},
        {"Md.java", "", "Markdown の読みの正規表現・区切り（会話の中身）"},
        {"Slash.java", "", "「/」の文の読みの正規表現（会話の中身）"},
        {"Side.java", "ZERO_WIDTH", "見えない字の一覧（会話の中身を整える）"},
        {"Conv.java", "\"ㅤ", "見えない字の一覧（会話の中身を整える）"},
        {"RemoteActivity.java", "replaceFirst(\"^[\\\\s　]+\"", "「/」の文の頭の空白（全角を含む）を外す正規表現（会話の中身）"},
        {"RemoteActivity.java", "equals(\"／\")", "全角の「／」も「/」と同じに扱う判定（入力の字）"},
        {"Style.java", "", "テーマの名前と説明をつなぐ記号・書体の使用許諾の英文（画面の字の本体は表から）"},
    };

    static boolean allowedLine(String file, String line) {
        for (String[] e : ALLOWED) if (file.equals(e[0]) && (e[1].isEmpty() || line.contains(e[1]))) return true;
        return false;
    }

    /** ソースの文字列のうち日本語を含む物を数える（コメント・文字・記録の文は読み飛ばす）。残りは「ファイル:行: 文字列」で出して数を返す。 */
    static int jaLiterals(Path src) throws Exception {
        List<Path> files = new ArrayList<>();
        try (Stream<Path> w = Files.walk(src)) {
            w.filter(x -> x.toString().endsWith(".java")).forEach(files::add);
        }
        Pattern logStmt = Pattern.compile("\\bLog\\.[a-z]\\(|android\\.util\\.Log\\.");
        List<String> left = new ArrayList<>();
        for (Path p : files) {
            String name = p.getFileName().toString();
            if (name.startsWith("Msg") && name.endsWith(".java") && !name.equals("Msg.java") && p.getParent().getFileName().toString().equals("core")) continue;   // 字の表そのもの
            String s = new String(Files.readAllBytes(p), StandardCharsets.UTF_8).replace("\r\n", "\n");
            String[] lines = s.split("\n", -1);
            int i = 0, line = 1, stmt = 0, len = s.length();
            while (i < len) {
                char c = s.charAt(i);
                if (c == '\n') { line++; i++; continue; }
                if (s.startsWith("//", i)) { while (i < len && s.charAt(i) != '\n') i++; continue; }
                if (s.startsWith("/*", i)) {
                    int j = s.indexOf("*/", i + 2);
                    for (int k = i; k < j; k++) if (s.charAt(k) == '\n') line++;
                    i = j + 2;
                    continue;
                }
                if (c == '\'') {
                    int j = i + 1;
                    while (s.charAt(j) != '\'') { if (s.charAt(j) == '\\') j++; j++; }
                    i = j + 1;
                    continue;
                }
                if (c == '"') {
                    int j = i + 1;
                    while (s.charAt(j) != '"') { if (s.charAt(j) == '\\') j++; j++; }
                    String lit = s.substring(i + 1, j);
                    boolean ja = false;
                    for (int k = 0; k < lit.length(); k++) if (isJapanese(lit.charAt(k))) { ja = true; break; }
                    if (ja && !logStmt.matcher(s.substring(stmt, i)).find() && !allowedLine(name, lines[line - 1])) {
                        left.add(name + ":" + line + ": " + lit);
                    }
                    i = j + 1;
                    continue;
                }
                if (c == ';' || c == '{' || c == '}') stmt = i + 1;
                i++;
            }
        }
        for (String l : left) System.out.println("  日本語が残る: " + l);
        ok(left.isEmpty(), "画面の字に日本語が残っていない（残り " + left.size() + "）");
        return left.size();
    }
}
