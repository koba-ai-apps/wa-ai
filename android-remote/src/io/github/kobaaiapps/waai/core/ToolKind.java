package io.github.kobaaiapps.waai.core;

import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * 会話の流れの「道具の行」の種類・印・変更件数の決め方（Android に依らない）。手本は PC 版の ui/tools.rs。
 * <b>サーバーが送るのは道具の名前と説明だけ</b>（道具の結果・失敗・実行中は送ってこない＝pc-remote の conv_tool）。だから:
 * <ul>
 * <li>種類は<b>名前の種類別</b>（読む／書く・直す／命令を打つ／その他）。読み上げの言葉と「変更 N 件」の数え方に使う（<b>字の色は変えない</b>）。
 *     結果の成功・失敗は付けない（来ていない物は作らない）。</li>
 * <li>実行中の印は、AI が動いている間（busy）の<b>最後の道具</b>に付ける＝推測（道具の結果が来ないので、終わったかは分からない）。</li>
 * <li>「変更 N 件」は、書く・直す道具が触れたファイルの数（説明＝ファイル名の違いを数える）。ファイル名の無い道具は数えない。</li>
 * </ul>
 * 名前は Claude Code（Read・Edit・Bash …）・Codex／Antigravity（shell・edit・read …）のどちらの書き方も読む（大文字小文字は問わない）。
 */
public final class ToolKind {
    private ToolKind() {
    }

    public enum Kind { READ, WRITE, RUN, OTHER }

    private static final Set<String> READ = set("read", "grep", "glob", "ls", "webfetch", "websearch", "web_search", "notebookread", "bashoutput",
            "todoread", "search", "fetch", "read_file", "view", "tool_search", "list", "find", "cat");
    private static final Set<String> WRITE = set("edit", "multiedit", "write", "notebookedit", "delete", "move", "apply_patch", "edit_file",
            "write_file", "create", "rename", "str_replace_editor", "str_replace_based_edit_tool");
    private static final Set<String> RUN = set("bash", "powershell", "shell", "killshell", "killbash", "exec", "exec_command", "run_shell_command",
            "execute", "terminal", "cmd", "sh", "shell_command", "local_shell");

    private static Set<String> set(String... a) {
        Set<String> s = new HashSet<>();
        for (String x : a) s.add(x);
        return s;
    }

    /** 道具の名前 → 種類。知らない名前・空は OTHER。 */
    public static Kind of(String name) {
        String n = name == null ? "" : name.trim().toLowerCase(Locale.ROOT);
        if (READ.contains(n)) return Kind.READ;
        if (WRITE.contains(n)) return Kind.WRITE;
        if (RUN.contains(n)) return Kind.RUN;
        return Kind.OTHER;
    }

    /** 種類の言葉（読み上げ・説明に使う＝色だけに頼らない）。 */
    public static String word(Kind k) {
        switch (k) {
            case READ: return Msg.t("tk.read");
            case WRITE: return Msg.t("tk.write");
            case RUN: return Msg.t("tk.run");
            default: return Msg.t("tk.other");
        }
    }

    /** 書く・直す道具が触れたファイルの数（説明が空の道具は数えない・同じ説明は 1 つ）。 */
    public static int changedFiles(List<Conv.Block> tools) {
        Set<String> seen = new HashSet<>();
        if (tools == null) return 0;
        for (Conv.Block b : tools) {
            if (b.kind != 't' || of(b.toolName()) != Kind.WRITE) continue;
            String d = b.toolDesc().trim();
            if (!d.isEmpty()) seen.add(d);
        }
        return seen.size();
    }

    /**
     * 「この中の変更 3 件」（0 件は空＝出さない）。スマホは束（続いたツール）ごとに数える＝PC の「この番の変更」（番の終わり）・
     * 「会話全体」（サイドバー）と数が違って見えないよう、範囲を字に入れる。
     */
    public static String changeText(int n) {
        return n <= 0 ? "" : Msg.n("tk.changes", n);
    }

    /**
     * 実行中に見える道具の塊の番（Block.seq）。AI が動いている間（busy）で、流れの最後の塊が道具の時だけ、その塊。
     * サーバーは道具の結果を送らない＝終わっているかは分からない（推測）。無ければ -1。
     */
    public static long runningSeq(List<Conv.Block> blocks, boolean busy) {
        if (!busy || blocks == null || blocks.isEmpty()) return -1;
        Conv.Block last = blocks.get(blocks.size() - 1);
        return last.kind == 't' ? last.seq : -1;
    }

    /** 実行中の印の字。PC 版と同じ「実行中…」（推測の断りは読み上げ RUNNING_NOTE() だけ）。 */
    public static String RUNNING() {
        return Msg.t("tool.running");
    }
    /** 実行中の印の読み上げ。 */
    public static String RUNNING_NOTE() {
        return Msg.t("tool.running_note");
    }
}
