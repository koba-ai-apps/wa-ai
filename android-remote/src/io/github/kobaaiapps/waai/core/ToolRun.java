package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * 会話の流れの「ツールの束」の見出しの文と、開いた時の 1 行（Orca との見比べの G2・P1/P2）。Android に依らない（試験は ToolRunTest）。
 * Orca (MIT, Copyright (c) 2026 Lovecast Inc.) の native-chat-tool-icon.ts（ツールの名前→種類）と native-chat-tool-run-sentence.ts
 * （束の見出しの文・使った順・済んだら過去形／動いている間は進行形・命令 1 つなら命令そのもの）の決まりを訳した。許諾文はリポジトリの THIRD_PARTY_NOTICES.md。
 * PC 版の同じ決まりは pc-client/core/src/tool_run.rs（言葉と表をそろえる）。
 * <ul>
 * <li>サーバーが送るのはツールの<b>名前と説明だけ</b>（pc-remote の conv_tool）。説明は Claude Code では description か触ったファイルの名前、
 *     Codex／Antigravity の CLI では命令そのもの（サーバーの live_tool_line）、Codex の記録では空。</li>
 * <li>種類は名前だけで決める（Claude Code・Codex・Antigravity・Gemini CLI の名前・大文字小文字は問わない）。MCP は名前の頭 {@code mcp__} だけで分かる
 *     （サーバーは今 Claude Code の MCP の頭を外して送る＝多くは「その他」に入る）。</li>
 * <li>済んだ束に ✓ は付けない（サーバーは結果を送らない＝成功の印に見える物を出さない）。済んだかは過去形の文で分かる。</li>
 * </ul>
 */
public final class ToolRun {
    private ToolRun() {
    }

    /** 種類（Orca の 11 種のうち browser と unknown を除き、命令は RUN）。並びは表の並び。 */
    public enum Cat { READ, SEARCH, LIST, RUN, EDIT, WEB, AGENT, PLAN, MCP, OTHER }

    /** 呼び出し 1 つ（名前と、サーバーが送った説明＝対象）。 */
    public static final class Call {
        public final String name;
        public final String target;

        public Call(String name, String target) {
            this.name = name == null ? "" : name.trim();
            this.target = target == null ? "" : target.trim();
        }
    }

    private static final Map<String, Cat> BY_NAME = new HashMap<>();

    private static void put(Cat c, String... names) {
        for (String n : names) BY_NAME.put(n, c);
    }

    static {
        // Claude Code・Codex・Antigravity（記録の名前と ACP の種類をサーバーが直した名前）・Gemini CLI
        put(Cat.READ, "read", "notebookread", "read_file", "read_many_files", "view_file", "view_file_outline", "view_code_item", "view", "view_image", "cat");
        put(Cat.SEARCH, "grep", "glob", "search", "find", "grep_search", "find_by_name", "codebase_search", "search_file_content");
        put(Cat.LIST, "ls", "list", "list_dir", "list_directory");
        put(Cat.RUN, "bash", "powershell", "shell", "terminal", "execute", "exec", "exec_command", "local_shell", "shell_command", "run_command",
                "run_commands", "run_shell_command", "run_terminal_cmd", "run_terminal_command", "cmd", "sh");
        put(Cat.EDIT, "edit", "multiedit", "write", "notebookedit", "str_replace", "str_replace_editor", "str_replace_based_edit_tool", "apply_patch",
                "edit_file", "write_file", "write_to_file", "replace", "replace_file_content", "multi_replace_file_content", "create", "delete", "move", "rename");
        put(Cat.WEB, "webfetch", "websearch", "web_search", "web search", "web_fetch", "google_web_search", "search_web", "read_url_content", "fetch");
        put(Cat.AGENT, "task", "agent", "subagent", "spawn_agent");
        put(Cat.PLAN, "todowrite", "update_plan", "update_steps", "write_todos");
        put(Cat.MCP, "list_mcp_resources", "list_mcp_resource_templates", "read_mcp_resource");
    }

    private static String low(String name) {
        return name == null ? "" : name.trim().toLowerCase(Locale.ROOT);
    }

    /** 名前 → 種類（知らない名前・空は OTHER）。 */
    public static Cat cat(String name) {
        String n = low(name);
        if (n.startsWith("mcp__")) return Cat.MCP;
        Cat c = BY_NAME.get(n);
        return c == null ? Cat.OTHER : c;
    }

    /** 塊の列（道具の塊だけ）→ 呼び出しの列。 */
    public static List<Call> calls(List<Conv.Block> tools) {
        List<Call> out = new ArrayList<>();
        if (tools == null) return out;
        for (Conv.Block b : tools) if (b.kind == 't') out.add(new Call(b.toolName(), b.toolDesc()));
        return out;
    }

    // ---- 見出しの文（Orca の NATIVE_CHAT_TOOL_RUN_SENTENCE_COPY を日本語の「〜を N 件読み、…しました」に）

    private static final String[] OBJ = {"ファイル", null, "フォルダ", "命令", "ファイル", "Web", "サブエージェント", "計画", "連携ツール", "ツール"};
    private static final String[] UNIT = {"件", "回", "件", "回", "件", "回", "件", "回", "回", "回"};
    /** つなぐ形（文の途中）。 */
    private static final String[] STEM = {"読み", "検索し", "見", "実行し", "編集し", "調べ", "動かし", "更新し", "使い", "使い"};
    /** 済んだ形（文の終わり）。 */
    private static final String[] PAST = {"読みました", "検索しました", "見ました", "実行しました", "編集しました", "調べました", "動かしました", "更新しました",
            "使いました", "使いました"};
    /** 動いている間の形（文の終わり）。 */
    private static final String[] PROG = {"読んでいます", "検索しています", "見ています", "実行しています", "編集しています", "調べています", "動かしています",
            "更新しています", "使っています", "使っています"};

    /** 表のキーの種類の名前（Cat の並びと同じ）。 */
    private static final String[] EN_CAT = {"read", "search", "list", "run", "edit", "web", "agent", "plan", "mcp", "other"};

    /** 束の見出しの文（✓ なし）。種類ごとに数え、使った順に「、」でつなぐ。済んだ 1 つだけの命令は命令そのもの。空は ""。 */
    public static String sentence(List<Call> calls, boolean live) {
        if (calls == null || calls.isEmpty()) return "";
        if (!live && calls.size() == 1 && cat(calls.get(0).name) == Cat.RUN && !calls.get(0).target.isEmpty()) return calls.get(0).target;
        Map<Cat, Integer> counts = new LinkedHashMap<>();
        for (Call c : calls) {
            Cat k = cat(c.name);
            Integer v = counts.get(k);
            counts.put(k, v == null ? 1 : v + 1);
        }
        StringBuilder s = new StringBuilder();
        String prevObj = null;
        int i = 0;
        if (Msg.isEn()) {   // English: 「Read 3 files, searched 2 times」＝種類ごとの文を表から（単数は .one）・2 つ目からは小文字で続ける
            for (Map.Entry<Cat, Integer> e : counts.entrySet()) {
                boolean last = ++i == counts.size();
                String seg = Msg.n("tool.s_" + EN_CAT[e.getKey().ordinal()] + (last && live ? "_prog" : "_past"), e.getValue());
                if (s.length() > 0) s.append(", ").append(Character.toLowerCase(seg.charAt(0))).append(seg.substring(1));
                else s.append(seg);
            }
            return s.toString();
        }
        for (Map.Entry<Cat, Integer> e : counts.entrySet()) {
            int k = e.getKey().ordinal();
            int n = e.getValue();
            boolean last = ++i == counts.size();
            String verb = last ? (live ? PROG[k] : PAST[k]) : STEM[k];
            if (s.length() > 0) s.append(Msg.t("cards.sep_items"));
            String obj = OBJ[k];
            if (e.getKey() == Cat.PLAN && n == 1) s.append(obj).append("を").append(verb);
            else if (obj == null) s.append(n).append(' ').append(UNIT[k]).append(verb);
            else if (obj.equals(prevObj)) s.append(n).append(' ').append(UNIT[k]).append("を").append(verb);
            else s.append(obj).append(obj.charAt(obj.length() - 1) < 0x80 ? " を " : "を ").append(n).append(' ').append(UNIT[k]).append(verb);   // 「Web を」は英字の後に空白
            prevObj = obj;
        }
        return s.toString();
    }

    /**
     * 束の見出し: 動いている間は進行形・済んだら過去形。✓ は外した（サーバーは結果を送らない＝成功の印に見える物を付けない）。
     */
    public static String heading(List<Call> calls, boolean live) {
        return sentence(calls, live);
    }

    // ---- 1 行（動詞・対象）

    /** 開いた束の 1 行の動詞（Orca の NATIVE_CHAT_TOOL_ROW_VERB_COPY を日本語の名詞に）。その他は名前そのもの。 */
    public static String verb(String name) {
        String n = low(name);
        switch (n) {
            case "write": case "write_file": case "write_to_file": return Msg.t("tool.v_write");
            case "create": return Msg.t("tool.v_create");
            case "delete": return Msg.t("tool.v_delete");
            case "move": case "rename": return Msg.t("tool.v_move");
            case "websearch": case "web_search": case "web search": case "google_web_search": case "search_web": return Msg.t("tool.v_websearch");
            default: break;
        }
        switch (cat(name)) {
            case READ: return Msg.t("tool.v_read");
            case SEARCH: return Msg.t("tool.v_search");
            case LIST: return Msg.t("tool.v_list");
            case RUN: return Msg.t("tool.v_run");
            case EDIT: return Msg.t("tool.v_edit");
            case WEB: return Msg.t("tool.v_webpage");
            case AGENT: return Msg.t("tool.v_agent");
            case PLAN: return Msg.t("tool.v_plan");
            case MCP: return mcpName(name);
            default: return name == null ? "" : name.trim();
        }
    }

    /** Web 検索の名前か（verb が「Web 検索」を返す名前）。 */
    private static boolean isWebSearch(String name) {
        switch (low(name)) {
            case "websearch": case "web_search": case "web search": case "google_web_search": case "search_web": return true;
            default: return false;
        }
    }

    /** MCP の名前「mcp__server__tool」→「server / tool」（頭が無ければそのまま）。 */
    static String mcpName(String name) {
        String n = name == null ? "" : name.trim();
        if (!n.toLowerCase(Locale.ROOT).startsWith("mcp__")) return n;
        String rest = n.substring(5);
        int i = rest.indexOf("__");
        return i < 0 ? rest : rest.substring(0, i) + " / " + rest.substring(i + 2);
    }

    /** 開いた束の 1 行の字「動詞  対象」（対象が無ければ動詞だけ）。 */
    public static String line(Call c) {
        String v = verb(c.name);
        return c.target.isEmpty() ? v : v.isEmpty() ? c.target : v + "  " + c.target;
    }

    /** 1 つだけのツールの行の動詞（命令で対象があれば ""＝命令そのものを見出しにする）。 */
    public static String loneVerb(Call c) {
        return cat(c.name) == Cat.RUN && !c.target.isEmpty() ? "" : verb(c.name);
    }

    /** 動いている束の見出しの横に出す、最後の呼び出し「実行中: npm test」。 */
    public static String latest(List<Call> calls) {
        if (calls == null || calls.isEmpty()) return "";
        Call c = calls.get(calls.size() - 1);
        String w;
        switch (cat(c.name)) {
            case LIST: w = Msg.t("tool.l_list"); break;
            case WEB: w = isWebSearch(c.name) ? Msg.t("tool.l_websearch") : Msg.t("tool.l_webpage"); break;
            case AGENT: w = Msg.t("tool.l_agent"); break;
            case PLAN: w = Msg.t("tool.l_plan"); break;
            case MCP: case OTHER: w = Msg.t("tool.l_using", "name", c.name.isEmpty() ? Msg.t("tool.fallback_tool") : verb(c.name)); break;
            default: w = Msg.t("tool.l_generic", "verb", verb(c.name)); break;
        }
        return c.target.isEmpty() ? w : w + ": " + c.target;
    }
}
