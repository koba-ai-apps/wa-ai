import java.io.File;

import io.github.kobaaiapps.waai.core.AgentMark;

/**
 * AI の種類のアイコンの決め（AgentMark）の試験（javac と java だけ）。引数＝リポジトリの根。
 * 全部の種類の担当に鍵と丸（頭文字・色）があること・鍵ごとの PNG があること（名前の食い違いを見つける）。
 */
public class AgentMarkTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    /** 画面のつなぎ（ソースの読み）: 一覧の上の絞り込みの丸カードもアイコン・会話の頭は入った時と題が替わった時にも畳みを計り直す。 */
    static void screens(String root) {
        String base = root + "/android-remote/src/io/github/kobaaiapps/waai/";
        String act = read(base + "RemoteActivity.java"), head = read(base + "ConvHeader.java");
        String row = act.substring(act.indexOf("private void addSrcRow("), act.indexOf("private LinearLayout addAgentRow("));
        eq(true, row.contains("AgentMark.key(k)") && row.contains("AgentIcon.view(this, mark,"), "絞り込みの丸札はアイコン");
        eq(true, row.contains("setOnLongClickListener") && row.contains("convNote(name)"), "押し続けると名前");
        eq(true, row.contains("Msg.t(k.isEmpty() ? \"ra.show_all\" : \"ra.show_ai\""), "読み上げは今まで通り名前入り");
        eq(true, row.contains("Msg.t(\"ra.all\")"), "「すべて」は字のまま");
        eq(true, head.contains("title.addTextChangedListener("), "題が替わった時に計り直す");
        String back = head.substring(head.indexOf("void setBackVisible("), head.indexOf("void setAgent("));
        eq(true, back.contains("refit();"), "会話に入った時（‹ 一覧が出る時）に計り直す");
    }

    static String read(String path) {
        try {
            return new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(path)), java.nio.charset.StandardCharsets.UTF_8);
        } catch (java.io.IOException e) {
            throw new AssertionError(e);
        }
    }

    public static void main(String[] args) {
        String[][] srcs = {{"claude", "claude", "C"}, {"codex", "codex", "X"}, {"gemini", "gemini", "G"}, {"antigravity", "antigravity", "A"},
                {"curcli", "cursor", "Cu"}, {"qwencli", "qwen", "Q"}, {"opencli", "opencode", "O"}, {"goosecli", "goose", "Go"}, {"kimicli", "kimi", "K"}};
        File logos = new File(args[0], "tact-icon/logos");
        for (String[] s : srcs) {
            eq(s[1], AgentMark.key(s[0]), "key " + s[0]);
            eq(s[2], AgentMark.initials(s[1]), "initials " + s[1]);
            eq(true, new File(logos, s[1] + ".png").isFile() || new File(logos, s[1] + ".ink.png").isFile(), "png " + s[1]);
        }
        eq(null, AgentMark.key("local"), "local はアイコンなし");
        eq(null, AgentMark.key("newone"), "知らない係はアイコンなし");
        eq("claude", AgentMark.key(""), "係の欄なしは Claude");
        eq(0, AgentMark.color("codex"), "Codex は本文の色");
        eq(0, AgentMark.color("cursor"), "Cursor は本文の色");
        eq(0xFFD97757, AgentMark.color("claude"), "Claude の色");
        eq(0xFF082DFF, AgentMark.color("qwen"), "Qwen の色");
        eq(0xFF1783FF, AgentMark.color("kimi"), "Kimi の色");
        eq("claude", AgentMark.usageKey(0), "使用量 0");
        eq("codex", AgentMark.usageKey(1), "使用量 1");
        eq("antigravity", AgentMark.usageKey(2), "使用量 2");
        eq(null, AgentMark.usageKey(-1), "使用量なし");
        eq("Claude", AgentMark.usageName(0), "名前 0");
        eq("Antigravity", AgentMark.usageName(2), "名前 2");
        screens(args[0]);
        System.out.println("AgentMarkTest: " + n + " 件 よし");
    }
}
