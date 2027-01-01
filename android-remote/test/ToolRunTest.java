import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ToolRun;
import io.github.kobaaiapps.waai.core.ToolRun.Cat;
import io.github.kobaaiapps.waai.core.ToolRun.Call;

/**
 * ツールの束の見出しの文と 1 行（core/ToolRun）の試験（javac と java だけ）。PC 版の pc-client/core/src/tool_run.rs の試験と同じ字をそろえる。
 */
public class ToolRunTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static Call c(String name, String target) {
        return new Call(name, target);
    }

    static List<Call> l(Call... a) {
        return Arrays.asList(a);
    }

    static Conv.Block blk(long seq, char k, String t) {
        return Conv.block("cb 1 " + seq + " " + k + " 1 " + Base64.getUrlEncoder().withoutPadding().encodeToString(t.getBytes(StandardCharsets.UTF_8)));
    }

    public static void main(String[] a) {
        cats();
        sentences();
        lines();
        latest();
        blocks();
        System.out.println("ToolRunTest ok（" + n + "）");
    }

    static void cats() {
        // Claude Code
        eq(Cat.READ, ToolRun.cat("Read"), "Read");
        eq(Cat.EDIT, ToolRun.cat("Edit"), "Edit");
        eq(Cat.EDIT, ToolRun.cat("Write"), "Write");
        eq(Cat.EDIT, ToolRun.cat("MultiEdit"), "MultiEdit");
        eq(Cat.EDIT, ToolRun.cat("NotebookEdit"), "NotebookEdit");
        eq(Cat.RUN, ToolRun.cat("Bash"), "Bash");
        eq(Cat.RUN, ToolRun.cat("PowerShell"), "PowerShell");
        eq(Cat.SEARCH, ToolRun.cat("Grep"), "Grep");
        eq(Cat.SEARCH, ToolRun.cat("Glob"), "Glob");
        eq(Cat.LIST, ToolRun.cat("LS"), "LS");
        eq(Cat.WEB, ToolRun.cat("WebFetch"), "WebFetch");
        eq(Cat.WEB, ToolRun.cat("WebSearch"), "WebSearch");
        eq(Cat.AGENT, ToolRun.cat("Task"), "Task");
        eq(Cat.AGENT, ToolRun.cat("Agent"), "Agent");
        eq(Cat.PLAN, ToolRun.cat("TodoWrite"), "TodoWrite");
        eq(Cat.MCP, ToolRun.cat("mcp__chat__send_message"), "MCP は頭で分かる");
        eq(Cat.OTHER, ToolRun.cat("BashOutput"), "命令の出力を見るのは命令を実行したと数えない（Orca と同じ）");
        eq(Cat.OTHER, ToolRun.cat("ExitPlanMode"), "ExitPlanMode");
        // Codex
        eq(Cat.RUN, ToolRun.cat("shell"), "Codex の shell");
        eq(Cat.RUN, ToolRun.cat("exec_command"), "Codex の exec_command");
        eq(Cat.RUN, ToolRun.cat("local_shell"), "Codex の local_shell");
        eq(Cat.RUN, ToolRun.cat("shell_command"), "Codex の shell_command");
        eq(Cat.EDIT, ToolRun.cat("apply_patch"), "Codex の apply_patch");
        eq(Cat.PLAN, ToolRun.cat("update_plan"), "Codex の update_plan");
        eq(Cat.WEB, ToolRun.cat("web_search"), "Codex の web_search");
        eq(Cat.AGENT, ToolRun.cat("spawn_agent"), "Codex の spawn_agent");
        eq(Cat.MCP, ToolRun.cat("read_mcp_resource"), "Codex の MCP の読み");
        eq(Cat.OTHER, ToolRun.cat("tool_search"), "Codex の tool_search");
        // Antigravity（サーバーが ACP の種類を直した名前・記録の名前）
        eq(Cat.READ, ToolRun.cat("read"), "agy の read");
        eq(Cat.EDIT, ToolRun.cat("edit"), "agy の edit");
        eq(Cat.EDIT, ToolRun.cat("delete"), "agy の delete");
        eq(Cat.EDIT, ToolRun.cat("move"), "agy の move");
        eq(Cat.SEARCH, ToolRun.cat("search"), "agy の search");
        eq(Cat.WEB, ToolRun.cat("fetch"), "agy の fetch");
        eq(Cat.OTHER, ToolRun.cat("think"), "agy の think");
        eq(Cat.READ, ToolRun.cat("view_file"), "agy の view_file");
        eq(Cat.SEARCH, ToolRun.cat("grep_search"), "agy の grep_search");
        eq(Cat.LIST, ToolRun.cat("list_dir"), "agy の list_dir");
        eq(Cat.RUN, ToolRun.cat("run_command"), "agy の run_command");
        eq(Cat.EDIT, ToolRun.cat("replace_file_content"), "agy の replace_file_content");
        eq(Cat.WEB, ToolRun.cat("read_url_content"), "agy の read_url_content");
        eq(Cat.PLAN, ToolRun.cat("update_steps"), "agy の update_steps");
        // 書き方の揺れ
        eq(Cat.READ, ToolRun.cat(" READ "), "大文字・前後の空白");
        eq(Cat.OTHER, ToolRun.cat("知らない道具"), "知らない名前");
        eq(Cat.OTHER, ToolRun.cat(""), "空");
        eq(Cat.OTHER, ToolRun.cat(null), "null");
    }

    static void sentences() {
        eq("ファイルを 3 件読み、1 件を編集しました",
                ToolRun.heading(l(c("Read", "a"), c("Read", "b"), c("Edit", "a"), c("Read", "c")), false), "同じ「ファイル」は 2 つ目で省く・数は種類ごと・✓ なし（点検 #35）");
        eq("ファイルを 3 件読み、1 件を編集しています",
                ToolRun.heading(l(c("Read", "a"), c("Read", "b"), c("Edit", "a"), c("Read", "c")), true), "動いている間は進行形・✓ なし");
        eq("命令を 1 回実行し、ファイルを 2 件読みました",
                ToolRun.heading(l(c("Bash", "テスト"), c("Read", "a"), c("Read", "b")), false), "使った順（数の多い順ではない）");
        eq("2 回検索し、フォルダを 1 件見、Web を 1 回調べ、ファイルを 1 件編集しました",
                ToolRun.sentence(l(c("Grep", ""), c("Glob", ""), c("LS", ""), c("WebFetch", "u"), c("Edit", "x")), false), "3 つ以上も「、」でつなぐ");
        eq("計画を更新し、サブエージェントを 2 件動かしました",
                ToolRun.sentence(l(c("TodoWrite", ""), c("Task", "a"), c("Agent", "b")), false), "計画は 1 回なら数を言わない");
        eq("計画を 2 回更新しました", ToolRun.sentence(l(c("TodoWrite", ""), c("update_plan", "")), false), "計画 2 回");
        eq("連携ツールを 1 回使い、ツールを 2 回使いました",
                ToolRun.sentence(l(c("mcp__a__b", ""), c("Skill", ""), c("think", "")), false), "MCP とその他");
        eq("npm test", ToolRun.sentence(l(c("Bash", "npm test")), false), "済んだ 1 つだけの命令は命令そのもの");
        eq("命令を 1 回実行しています", ToolRun.sentence(l(c("Bash", "npm test")), true), "動いている間は文（命令は横の最新に出す）");
        eq("命令を 1 回実行しました", ToolRun.sentence(l(c("shell", "")), false), "命令が空なら文");
        eq("ファイルを 1 件読みました", ToolRun.sentence(l(c("Read", "a")), false), "1 つだけの読みは文");
        eq("", ToolRun.heading(new ArrayList<Call>(), false), "空");
        eq("", ToolRun.heading(null, true), "null");
    }

    static void lines() {
        eq("読み込み  app.py", ToolRun.line(c("Read", "app.py")), "読む");
        eq("編集  app.py", ToolRun.line(c("Edit", "app.py")), "編集");
        eq("書き込み  memo.md", ToolRun.line(c("Write", "memo.md")), "Write は書き込み");
        eq("削除  old.txt", ToolRun.line(c("delete", "old.txt")), "削除");
        eq("移動", ToolRun.line(c("move", "")), "対象が無ければ動詞だけ");
        eq("実行  npm test", ToolRun.line(c("Bash", "npm test")), "命令");
        eq("検索  notify を探す", ToolRun.line(c("Grep", "notify を探す")), "検索");
        eq("一覧  src", ToolRun.line(c("list_dir", "src")), "一覧");
        eq("Web 検索  天気", ToolRun.line(c("WebSearch", "天気")), "Web 検索");
        eq("Web ページ  https://x", ToolRun.line(c("WebFetch", "https://x")), "Web ページ");
        eq("サブエージェント  調べ物", ToolRun.line(c("Task", "調べ物")), "サブエージェント");
        eq("計画の更新", ToolRun.line(c("TodoWrite", "")), "計画");
        eq("chat / send_message", ToolRun.line(c("mcp__chat__send_message", "")), "MCP は「server / tool」");
        eq("ExitPlanMode  x", ToolRun.line(c("ExitPlanMode", "x")), "その他は名前そのもの");
        eq("", ToolRun.loneVerb(c("Bash", "npm test")), "1 つだけの命令は動詞なし（命令そのもの）");
        eq("実行", ToolRun.loneVerb(c("shell", "")), "命令が空なら動詞");
        eq("読み込み", ToolRun.loneVerb(c("Read", "a")), "命令でなければ動詞");
    }

    static void latest() {
        eq("実行中: npm test", ToolRun.latest(l(c("Read", "a"), c("Bash", "npm test"))), "最後の呼び出し");
        eq("読み込み中: a.py", ToolRun.latest(l(c("Read", "a.py"))), "読む");
        eq("編集中", ToolRun.latest(l(c("edit", ""))), "対象なし");
        eq("一覧を確認中: src", ToolRun.latest(l(c("LS", "src"))), "一覧");
        eq("Web 検索中: 天気", ToolRun.latest(l(c("WebSearch", "天気"))), "Web 検索");
        eq("Web ページを確認中", ToolRun.latest(l(c("fetch", ""))), "Web ページ");
        eq("サブエージェントが作業中: 調べ物", ToolRun.latest(l(c("Task", "調べ物"))), "サブエージェント");
        eq("計画を更新中", ToolRun.latest(l(c("update_plan", ""))), "計画");
        eq("think を使用中", ToolRun.latest(l(c("think", ""))), "その他");
        eq("", ToolRun.latest(new ArrayList<Call>()), "空");
    }

    static void blocks() {
        List<Conv.Block> b = new ArrayList<>();
        b.add(blk(1, 't', "Read\ta.csv"));
        b.add(blk(2, 'a', "文"));
        b.add(blk(3, 't', "Edit\ta.csv\n-1\n+2"));
        List<Call> cs = ToolRun.calls(b);
        eq(2, cs.size(), "道具の塊だけ");
        eq("a.csv", cs.get(1).target, "説明は最初の改行まで（差分は入らない）");
        eq("ファイルを 1 件読み、1 件を編集しました", ToolRun.heading(cs, false), "塊から");
        eq(0, ToolRun.calls(null).size(), "null");
    }
}
