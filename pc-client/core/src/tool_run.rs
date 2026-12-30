//! 会話の流れの「ツールの束」の見出しの文と、開いた時の1行（Orca との見比べの G2・P1/P2）。画面を持たない純粋な関数（画面は `app/src/ui/tools.rs` が描くだけ）。
//!
//! Orca (MIT, Copyright (c) 2026 Lovecast Inc.) の `native-chat-tool-icon.ts`（ツールの名前→種類）と `native-chat-tool-run-sentence.ts`
//! （束の見出しの文・使った順・済んだら過去形／動いている間は進行形・命令1つなら命令そのもの）の決まりを訳した。許諾文はリポジトリの `THIRD_PARTY_NOTICES.md`。
//! スマホの同じ決まりは `android-remote/src/io/github/kobaaiapps/waai/core/ToolRun.java`（言葉と表をそろえる）。
//!
//! - サーバーが送るのはツールの**名前と説明だけ**（`pc-remote` の `conv_tool`）。説明は Claude Code では description か触ったファイルの名前、
//!   Codex／Antigravity の CLI では命令そのもの、Codex の記録では空。
//! - 種類は名前だけで決める（Claude Code・Codex・Antigravity・Gemini CLI の名前・大文字小文字は問わない）。MCP は頭の `mcp__` だけで分かる
//!   （サーバーは今 Claude Code の MCP の頭を外して送る＝多くは「その他」に入る）。
//! - 済んだ束の見出しに ✓ は付けない（サーバーは結果を送らない＝成功の印に見えるものを出さない）。済んだ・動いているは過去形と進行形で分かる。
use crate::i18n::{t, tf};

/// 種類（Orca の 11 種のうち browser と unknown を除き、命令は `Run`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Search,
    List,
    Run,
    Edit,
    Web,
    Agent,
    Plan,
    Mcp,
    Other,
}

/// 呼び出し1つ（名前と、サーバーが送った説明＝対象）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call<'a> {
    pub name: &'a str,
    pub target: &'a str,
}

impl<'a> Call<'a> {
    pub fn new(name: &'a str, target: &'a str) -> Self {
        Call { name: name.trim(), target: target.trim() }
    }
}

const READ: &[&str] = &["read", "notebookread", "read_file", "read_many_files", "view_file", "view_file_outline", "view_code_item", "view", "view_image", "cat"];
const SEARCH: &[&str] = &["grep", "glob", "search", "find", "grep_search", "find_by_name", "codebase_search", "search_file_content"];
const LIST: &[&str] = &["ls", "list", "list_dir", "list_directory"];
const RUN: &[&str] = &[
    "bash", "powershell", "shell", "terminal", "execute", "exec", "exec_command", "local_shell", "shell_command", "run_command", "run_commands",
    "run_shell_command", "run_terminal_cmd", "run_terminal_command", "cmd", "sh",
];
const EDIT: &[&str] = &[
    "edit", "multiedit", "write", "notebookedit", "str_replace", "str_replace_editor", "str_replace_based_edit_tool", "apply_patch", "edit_file", "write_file",
    "write_to_file", "replace", "replace_file_content", "multi_replace_file_content", "create", "delete", "move", "rename",
];
const WEB: &[&str] = &["webfetch", "websearch", "web_search", "web search", "web_fetch", "google_web_search", "search_web", "read_url_content", "fetch"];
const AGENT: &[&str] = &["task", "agent", "subagent", "spawn_agent"];
const PLAN: &[&str] = &["todowrite", "update_plan", "update_steps", "write_todos"];
const MCP: &[&str] = &["list_mcp_resources", "list_mcp_resource_templates", "read_mcp_resource"];

/// 名前 → 種類（知らない名前・空は `Other`）。
pub fn kind(name: &str) -> Kind {
    let n = name.trim().to_lowercase();
    if n.starts_with("mcp__") {
        return Kind::Mcp;
    }
    let n = n.as_str();
    for (list, k) in [(READ, Kind::Read), (SEARCH, Kind::Search), (LIST, Kind::List), (RUN, Kind::Run), (EDIT, Kind::Edit), (WEB, Kind::Web), (AGENT, Kind::Agent), (PLAN, Kind::Plan), (MCP, Kind::Mcp)] {
        if list.contains(&n) {
            return k;
        }
    }
    Kind::Other
}

/// 見出しの文の言葉（目的語・数の単位・つなぐ形・済んだ形・動いている間の形）。Orca の `NATIVE_CHAT_TOOL_RUN_SENTENCE_COPY` を日本語に。
fn words(k: Kind) -> (Option<&'static str>, &'static str, &'static str, &'static str, &'static str) {
    match k {
        Kind::Read => (Some("ファイル"), "件", "読み", "読みました", "読んでいます"),
        Kind::Search => (None, "回", "検索し", "検索しました", "検索しています"),
        Kind::List => (Some("フォルダ"), "件", "見", "見ました", "見ています"),
        Kind::Run => (Some("命令"), "回", "実行し", "実行しました", "実行しています"),
        Kind::Edit => (Some("ファイル"), "件", "編集し", "編集しました", "編集しています"),
        Kind::Web => (Some("Web"), "回", "調べ", "調べました", "調べています"),
        Kind::Agent => (Some(t("tool.v_agent")), "件", "動かし", "動かしました", "動かしています"),
        Kind::Plan => (Some("計画"), "回", "更新し", "更新しました", "更新しています"),
        Kind::Mcp => (Some("連携ツール"), "回", "使い", "使いました", "使っています"),
        Kind::Other => (Some(t("tool.fallback_tool")), "回", "使い", "使いました", "使っています"),
    }
}

/// 束の見出しの文（✓ なし）。種類ごとに数え、使った順に「、」でつなぐ。済んだ1つだけの命令は命令そのもの。空は ""。
pub fn sentence(calls: &[Call], live: bool) -> String {
    if let [only] = calls {
        if !live && kind(only.name) == Kind::Run && !only.target.is_empty() {
            return only.target.to_owned();
        }
    }
    let mut counts: Vec<(Kind, u32)> = Vec::new();
    for c in calls {
        let k = kind(c.name);
        match counts.iter_mut().find(|(x, _)| *x == k) {
            Some((_, n)) => *n += 1,
            None => counts.push((k, 1)),
        }
    }
    if crate::i18n::lang() == crate::i18n::Lang::En {
        return sentence_en(&counts, live);
    }
    let mut out = String::new();
    let mut prev: Option<&str> = None;
    for (i, &(k, n)) in counts.iter().enumerate() {
        let (obj, unit, stem, past, prog) = words(k);
        let verb = if i + 1 < counts.len() { stem } else if live { prog } else { past };
        if !out.is_empty() {
            out.push('、');
        }
        match obj {
            Some(o) if k == Kind::Plan && n == 1 => out.push_str(&format!("{o}を{verb}")),
            None => out.push_str(&format!("{n} {unit}{verb}")),
            Some(o) if prev == Some(o) => out.push_str(&format!("{n} {unit}を{verb}")),
            // 「Web を」は英字の後に空白
            Some(o) => out.push_str(&format!("{o}{} {n} {unit}{verb}", if o.ends_with(|c: char| c.is_ascii()) { " を" } else { "を" })),
        }
        prev = obj;
    }
    out
}

/// 英語の見出しの文: 種類ごとに数え、使った順に「, 」でつなぐ（最後だけ、動いている間は進行形）。「Read 3 files, searched 2 times」。
fn sentence_en(counts: &[(Kind, u32)], live: bool) -> String {
    use crate::i18n::tn;
    let mut out = String::new();
    for (i, &(k, n)) in counts.iter().enumerate() {
        let tense = if i + 1 == counts.len() && live { "prog" } else { "past" };
        let name = match k {
            Kind::Read => "read",
            Kind::Search => "search",
            Kind::List => "list",
            Kind::Run => "run",
            Kind::Edit => "edit",
            Kind::Web => "web",
            Kind::Agent => "agent",
            Kind::Plan => "plan",
            Kind::Mcp => "mcp",
            Kind::Other => "other",
        };
        let key = match (name, tense) {
            ("read", "past") => "tool.s_read_past",
            ("read", _) => "tool.s_read_prog",
            ("search", "past") => "tool.s_search_past",
            ("search", _) => "tool.s_search_prog",
            ("list", "past") => "tool.s_list_past",
            ("list", _) => "tool.s_list_prog",
            ("run", "past") => "tool.s_run_past",
            ("run", _) => "tool.s_run_prog",
            ("edit", "past") => "tool.s_edit_past",
            ("edit", _) => "tool.s_edit_prog",
            ("web", "past") => "tool.s_web_past",
            ("web", _) => "tool.s_web_prog",
            ("agent", "past") => "tool.s_agent_past",
            ("agent", _) => "tool.s_agent_prog",
            ("plan", "past") => "tool.s_plan_past",
            ("plan", _) => "tool.s_plan_prog",
            ("mcp", "past") => "tool.s_mcp_past",
            ("mcp", _) => "tool.s_mcp_prog",
            (_, "past") => "tool.s_other_past",
            _ => "tool.s_other_prog",
        };
        let mut part = tn(key, i64::from(n), &[]);
        if i > 0 {
            // 2つ目からは文の途中＝頭を小文字に
            if let Some(c) = part.chars().next() {
                part = format!("{}{}", c.to_ascii_lowercase(), &part[c.len_utf8()..]);
            }
            out.push_str(", ");
        }
        out.push_str(&part);
    }
    out
}

/// 束の見出し: 動いている間は進行形・済んだら過去形（✓ は付けない＝成功の印ではないため）。
pub fn heading(calls: &[Call], live: bool) -> String {
    sentence(calls, live)
}

/// 開いた束の1行の動詞（Orca の `NATIVE_CHAT_TOOL_ROW_VERB_COPY` を日本語の名詞に）。その他は名前そのもの。
pub fn verb(name: &str) -> String {
    match name.trim().to_lowercase().as_str() {
        "write" | "write_file" | "write_to_file" => return t("tool.v_write").into(),
        "create" => return t("tool.v_create").into(),
        "delete" => return t("tool.v_delete").into(),
        "move" | "rename" => return t("tool.v_move").into(),
        "websearch" | "web_search" | "web search" | "google_web_search" | "search_web" => return t("tool.v_websearch").into(),
        _ => {}
    }
    match kind(name) {
        Kind::Read => t("tool.v_read").into(),
        Kind::Search => t("tool.v_search").into(),
        Kind::List => t("tool.v_list").into(),
        Kind::Run => t("tool.v_run").into(),
        Kind::Edit => t("tool.v_edit").into(),
        Kind::Web => t("tool.v_webpage").into(),
        Kind::Agent => t("tool.v_agent").into(),
        Kind::Plan => t("tool.v_plan").into(),
        Kind::Mcp => mcp_name(name),
        Kind::Other => name.trim().to_owned(),
    }
}

/// ウェブ検索のツールの名前か。
fn is_web_search(name: &str) -> bool {
    matches!(name.trim().to_lowercase().as_str(), "websearch" | "web_search" | "web search" | "google_web_search" | "search_web")
}

/// MCP の名前「mcp__server__tool」→「server / tool」（頭が無ければそのまま）。
fn mcp_name(name: &str) -> String {
    let n = name.trim();
    if !n.to_lowercase().starts_with("mcp__") {
        return n.to_owned();
    }
    let rest = &n[5..];
    match rest.split_once("__") {
        Some((server, tool)) => format!("{server} / {tool}"),
        None => rest.to_owned(),
    }
}

/// 開いた束の1行の字「動詞  対象」（対象が無ければ動詞だけ）。
pub fn line(c: &Call) -> String {
    join(&verb(c.name), c.target)
}

/// 1つだけのツールの行の動詞（命令で対象があれば ""＝命令そのものを見出しにする）。
pub fn lone_verb(c: &Call) -> String {
    if kind(c.name) == Kind::Run && !c.target.is_empty() { String::new() } else { verb(c.name) }
}

/// 「動詞  対象」（どちらかが空ならもう片方だけ）。読み上げ・試験の名札にも使う。
pub fn join(verb: &str, target: &str) -> String {
    match (verb.is_empty(), target.is_empty()) {
        (_, true) => verb.to_owned(),
        (true, false) => target.to_owned(),
        _ => format!("{verb}  {target}"),
    }
}

/// 動いている束の見出しの横に出す、最後の呼び出し「実行中: npm test」。
pub fn latest(calls: &[Call]) -> String {
    let Some(c) = calls.last() else { return String::new() };
    let w = match kind(c.name) {
        Kind::List => t("tool.l_list").to_owned(),
        Kind::Web if is_web_search(c.name) => t("tool.l_websearch").to_owned(),
        Kind::Web => t("tool.l_webpage").to_owned(),
        Kind::Agent => t("tool.l_agent").to_owned(),
        Kind::Plan => t("tool.l_plan").to_owned(),
        Kind::Mcp | Kind::Other => tf("tool.l_using", &[("name", &(if c.name.is_empty() { t("tool.fallback_tool").to_owned() } else { verb(c.name) }).to_string())]),
        _ => tf("tool.l_generic", &[("verb", &(verb(c.name)).to_string())]),
    };
    if c.target.is_empty() { w } else { format!("{w}: {}", c.target) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c<'a>(name: &'a str, target: &'a str) -> Call<'a> {
        Call::new(name, target)
    }

    #[test]
    fn names_from_claude_codex_and_antigravity_map_to_kinds() {
        let cases = [
            // Claude Code
            ("Read", Kind::Read),
            ("Edit", Kind::Edit),
            ("Write", Kind::Edit),
            ("MultiEdit", Kind::Edit),
            ("NotebookEdit", Kind::Edit),
            ("Bash", Kind::Run),
            ("PowerShell", Kind::Run),
            ("Grep", Kind::Search),
            ("Glob", Kind::Search),
            ("LS", Kind::List),
            ("WebFetch", Kind::Web),
            ("WebSearch", Kind::Web),
            ("Task", Kind::Agent),
            ("Agent", Kind::Agent),
            ("TodoWrite", Kind::Plan),
            ("mcp__slack__send_message", Kind::Mcp),
            ("BashOutput", Kind::Other),
            ("ExitPlanMode", Kind::Other),
            // Codex
            ("shell", Kind::Run),
            ("exec_command", Kind::Run),
            ("local_shell", Kind::Run),
            ("shell_command", Kind::Run),
            ("apply_patch", Kind::Edit),
            ("update_plan", Kind::Plan),
            ("web_search", Kind::Web),
            ("spawn_agent", Kind::Agent),
            ("read_mcp_resource", Kind::Mcp),
            ("tool_search", Kind::Other),
            // Antigravity（サーバーが ACP の種類を直した名前・記録の名前）
            ("read", Kind::Read),
            ("edit", Kind::Edit),
            ("delete", Kind::Edit),
            ("move", Kind::Edit),
            ("search", Kind::Search),
            ("fetch", Kind::Web),
            ("think", Kind::Other),
            ("view_file", Kind::Read),
            ("grep_search", Kind::Search),
            ("list_dir", Kind::List),
            ("run_command", Kind::Run),
            ("replace_file_content", Kind::Edit),
            ("read_url_content", Kind::Web),
            ("update_steps", Kind::Plan),
            // 書き方の揺れ
            (" READ ", Kind::Read),
            ("知らない道具", Kind::Other),
            ("", Kind::Other),
        ];
        for (name, want) in cases {
            assert_eq!(kind(name), want, "{name}");
        }
    }

    #[test]
    fn the_heading_counts_kinds_in_first_use_order_past_with_a_check_or_progressive_while_live() {
        let run = [c("Read", "a"), c("Read", "b"), c("Edit", "a"), c("Read", "c")];
        assert_eq!(heading(&run, false), "ファイルを 3 件読み、1 件を編集しました", "同じ「ファイル」は2つ目で省く・✓ は付けない");
        assert_eq!(heading(&run, true), "ファイルを 3 件読み、1 件を編集しています", "動いている間は進行形");
        assert_eq!(heading(&[c("Bash", "テスト"), c("Read", "a"), c("Read", "b")], false), "命令を 1 回実行し、ファイルを 2 件読みました", "使った順");
        assert_eq!(
            sentence(&[c("Grep", ""), c("Glob", ""), c("LS", ""), c("WebFetch", "u"), c("Edit", "x")], false),
            "2 回検索し、フォルダを 1 件見、Web を 1 回調べ、ファイルを 1 件編集しました"
        );
        assert_eq!(sentence(&[c("TodoWrite", ""), c("Task", "a"), c("Agent", "b")], false), "計画を更新し、サブエージェントを 2 件動かしました");
        assert_eq!(sentence(&[c("TodoWrite", ""), c("update_plan", "")], false), "計画を 2 回更新しました");
        assert_eq!(sentence(&[c("mcp__a__b", ""), c("Skill", ""), c("think", "")], false), "連携ツールを 1 回使い、ツールを 2 回使いました");
        assert_eq!(heading(&[], false), "");
        assert_eq!(heading(&[], true), "");
    }

    #[test]
    fn a_lone_settled_command_is_its_own_heading() {
        assert_eq!(sentence(&[c("Bash", "npm test")], false), "npm test");
        assert_eq!(sentence(&[c("Bash", "npm test")], true), "命令を 1 回実行しています", "動いている間は文（命令は横の最新に）");
        assert_eq!(sentence(&[c("shell", "")], false), "命令を 1 回実行しました", "命令が空なら文");
        assert_eq!(sentence(&[c("Read", "a")], false), "ファイルを 1 件読みました");
        assert_eq!(lone_verb(&c("Bash", "npm test")), "");
        assert_eq!(lone_verb(&c("shell", "")), "実行");
        assert_eq!(lone_verb(&c("Read", "a")), "読み込み");
    }

    #[test]
    fn each_call_is_a_verb_then_its_target() {
        let cases = [
            (c("Read", "app.py"), "読み込み  app.py"),
            (c("Edit", "app.py"), "編集  app.py"),
            (c("Write", "memo.md"), "書き込み  memo.md"),
            (c("delete", "old.txt"), "削除  old.txt"),
            (c("move", ""), "移動"),
            (c("Bash", "npm test"), "実行  npm test"),
            (c("Grep", "notify を探す"), "検索  notify を探す"),
            (c("list_dir", "src"), "一覧  src"),
            (c("WebSearch", "天気"), "Web 検索  天気"),
            (c("WebFetch", "https://x"), "Web ページ  https://x"),
            (c("Task", "調べ物"), "サブエージェント  調べ物"),
            (c("TodoWrite", ""), "計画の更新"),
            (c("mcp__slack__send_message", ""), "slack / send_message"),
            (c("ExitPlanMode", "x"), "ExitPlanMode  x"),
        ];
        for (call, want) in cases {
            assert_eq!(line(&call), want, "{call:?}");
        }
        assert_eq!(join("", "npm test"), "npm test");
    }

    #[test]
    fn the_latest_call_reads_as_what_is_going_on_now() {
        assert_eq!(latest(&[c("Read", "a"), c("Bash", "npm test")]), "実行中: npm test");
        assert_eq!(latest(&[c("Read", "a.py")]), "読み込み中: a.py");
        assert_eq!(latest(&[c("edit", "")]), "編集中");
        assert_eq!(latest(&[c("LS", "src")]), "一覧を確認中: src");
        assert_eq!(latest(&[c("WebSearch", "天気")]), "Web 検索中: 天気");
        assert_eq!(latest(&[c("fetch", "")]), "Web ページを確認中");
        assert_eq!(latest(&[c("Task", "調べ物")]), "サブエージェントが作業中: 調べ物");
        assert_eq!(latest(&[c("update_plan", "")]), "計画を更新中");
        assert_eq!(latest(&[c("think", "")]), "think を使用中");
        assert_eq!(latest(&[]), "");
    }
}
