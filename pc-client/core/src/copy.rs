//! コピーする字（会話の文1つ・コードの枠・ツールの行）。画面を持たない純粋な関数（画面は `app/src/ui/copy.rs` がボタンを出して呼ぶだけ）。
//! スマホの同じ決まりは `android-remote/src/io/github/kobaaiapps/waai/core/CopyText.java`（字の作りをそろえる）。
//!
//! - **写す字は元の字（Markdown のまま）**。画面の飾り（太字・見出しの大きさ・区切りの帯・箇条書きの点）を外した字にはしない
//!   （貼った先でそのまま Markdown として読める・AI へ貼り直しても同じ意味になる）。コードの枠は中身だけ（囲みの ``` は付けない）。
//! - 画面だけの物は入れない: 長い文を畳んだ「続きを読む」・省いた所の「…」・実行中の印・時刻。畳んでいても全文を写す。
//! - 見えない字は外す（幅の無い空白・字の向きを変える印・BOM・ソフトハイフン・改行とタブ以外の制御の字）。絵文字をつなぐ ZWJ（U+200D）は残す（外すと絵文字が割れる）。
//! - 鍵・合言葉はサーバーが送る前に伏せている（`pc-remote` の `secret_redact`）。ここにあるのは伏せた後の字だけ＝伏せた中身は写しようが無い。

/// 写す字から外す、見えない字か。
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{00ad}'                      // ソフトハイフン
        | '\u{200b}' | '\u{200c}'       // 幅の無い空白・幅の無い非接合子
        | '\u{200e}' | '\u{200f}'       // 左から右・右から左の印
        | '\u{202a}'..='\u{202e}'       // 字の向きの埋め込み・上書き
        | '\u{2060}'..='\u{2064}'       // 語をつなぐ印・見えない演算子
        | '\u{2066}'..='\u{2069}'       // 字の向きの分離
        | '\u{feff}'                    // BOM
    ) || (c.is_control() && c != '\n' && c != '\t')
}

/// 写す字の掃除: 改行を `\n` にそろえ、見えない字を外し、頭と終わりの空の行・空白を落とす（行の中の字・行頭の字下げはそのまま）。
pub fn clean(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let out: String = s.chars().filter(|&c| !invisible(c)).collect();
    // 頭は空の行だけ落とす（1行目の字下げはコードの意味なので残す）
    let start = out.lines().take_while(|l| l.trim().is_empty()).map(|l| l.len() + 1).sum::<usize>().min(out.len());
    out[start..].trim_end().to_owned()
}

/// 会話の文1つ（AI の返事・自分の発言）を写す字。元の Markdown のまま。
pub fn message(text: &str) -> String {
    clean(text)
}

/// 本文の中のコードの枠の中身（出てくる順）。画面の Markdown（`app/src/ui/md.rs`）と同じ読み方:
/// 頭が ``` の行（前の空白は無視）で入り、次の頭が ``` の行で出る・閉じが無ければ終わりまで・中身が空の枠は数えない（画面にも出ない）。
pub fn code_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf: Option<String> = None;
    for raw in text.lines() {
        if raw.trim_start().starts_with("```") {
            match buf.take() {
                Some(b) => push_code(&mut out, &b),
                None => buf = Some(String::new()),
            }
            continue;
        }
        if let Some(b) = buf.as_mut() {
            b.push_str(raw);
            b.push('\n');
        }
    }
    if let Some(b) = buf {
        push_code(&mut out, &b);
    }
    out
}

fn push_code(out: &mut Vec<String>, buf: &str) {
    if !buf.is_empty() {
        out.push(code(buf));
    }
}

/// コードの枠1つの中身を写す字（終わりの改行は落とす・頭の字下げは残す）。
pub fn code(body: &str) -> String {
    let s = body.replace("\r\n", "\n");
    let s: String = s.chars().filter(|&c| !invisible(c)).collect();
    s.trim_end_matches(['\n', ' ', '\t']).to_owned()
}

/// ツールの行1つを写す字: 対象（命令・ファイル名・説明）の1行と、続けて中身（差分の行・結果の字）。
/// 中身が無い・対象と同じなら対象だけ。対象が空なら名前。
pub fn tool(name: &str, summary: &str, body: &str) -> String {
    let head = if summary.trim().is_empty() { name.trim() } else { summary.trim() };
    let body = body.trim_end();
    if body.trim().is_empty() || body.trim() == head {
        return clean(head);
    }
    clean(&format!("{head}\n{body}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_copied_as_the_original_markdown_without_invisible_characters() {
        let md = "\u{feff}## 見出し\r\n\r\n- **太字**の点\u{200b}\n\n| 🟩 **済み** 🟩 |\n|:---:|\n\n`x`\u{202e}\n\n";
        assert_eq!(message(md), "## 見出し\n\n- **太字**の点\n\n| 🟩 **済み** 🟩 |\n|:---:|\n\n`x`");
        // 絵文字をつなぐ ZWJ は残す・タブと字下げも残す
        assert_eq!(message("👨\u{200d}👩\u{200d}👧\n\tインデント"), "👨\u{200d}👩\u{200d}👧\n\tインデント");
        // 頭の空の行は落とすが、1行目の字下げは残す
        assert_eq!(message("\n\n    let x = 1;\n"), "    let x = 1;");
        // 端末の色の印（ESC）などの制御の字は外す
        assert_eq!(message("a\u{1b}[31mb\u{7}"), "a[31mb");
        assert_eq!(message(""), "");
    }

    #[test]
    fn code_blocks_are_the_insides_of_the_fences_in_order() {
        let md = "前置き\n```rust\nfn main() {\n    println!(\"x\");\n}\n```\n間\n  ```\n```\n後ろ\n```sh\nls -la\n";
        // 2つ目は中身が空（画面にも出ない）＝数えない・3つ目は閉じが無い＝終わりまで
        assert_eq!(code_blocks(md), vec!["fn main() {\n    println!(\"x\");\n}".to_owned(), "ls -la".to_owned()]);
        assert!(code_blocks("コードの無い文").is_empty());
        // 枠の中の見えない字も外す・頭の字下げは残す
        assert_eq!(code_blocks("```\n\u{200b}  a\n\n```"), vec!["  a".to_owned()]);
        assert_eq!(code("x\r\ny\n\n"), "x\ny");
    }

    #[test]
    fn a_tool_row_is_its_target_line_then_its_body() {
        assert_eq!(tool("Bash", "npm test", "ok 12 passed\n"), "npm test\nok 12 passed");
        assert_eq!(tool("Edit", "src/a.rs", " c\n-古い\n+新しい"), "src/a.rs\n c\n-古い\n+新しい");
        // 中身が無い・対象と同じ時は対象だけ・対象が空なら名前
        assert_eq!(tool("Read", "a.rs", ""), "a.rs");
        assert_eq!(tool("Edit", "nodiff.rs", "nodiff.rs"), "nodiff.rs");
        assert_eq!(tool("TodoWrite", "  ", ""), "TodoWrite");
    }
}
