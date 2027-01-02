//! 画面の字の表（`pc_core::i18n::TABLE`）とソースの突き合わせ（英語切り替え 段1）。
//! - ソースの `t("キー")`・`tr("キー")`・`tf("キー", …)`・`tn("キー", …)` のキーが全部、表にある。
//! - 表のキーが全部、どこかのソースで使われている（使われない字を溜めない・動的に組むキーは下の表）。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rs_files(&root.join("src"), &mut files);
    rs_files(&root.join("../core/src"), &mut files);
    files.into_iter().filter(|p| !p.ends_with("table.rs")).map(|p| (p.clone(), std::fs::read_to_string(&p).unwrap())).collect()
}

/// `t("キー"` の形の呼びからキーを拾う（`t`・`tr`・`tf`・`tn`・`one`・`lookup`。前が識別子の字・`.` でない物。`i18n::t(` のような道つきも拾う。`(` と `"` の間の改行・空白は飛ばす）。
fn used_keys(src: &str) -> Vec<String> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    for name in ["t", "tr", "tf", "tn", "one", "lookup"] {
        let pat = format!("{name}(");
        let mut from = 0;
        while let Some(i) = src[from..].find(&pat) {
            let at = from + i;
            let prev = if at == 0 { b' ' } else { b[at - 1] };
            let path_ok = prev == b':' && src[..at].ends_with("i18n::");
            let ok = path_ok || !(prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'.' || prev == b':');
            let mut start = at + pat.len();
            while start < b.len() && (b[start] as char).is_whitespace() {
                start += 1;
            }
            if ok && b.get(start) == Some(&b'"') {
                let start = start + 1;
                if let Some(end) = src[start..].find('"') {
                    let key = &src[start..start + end];
                    // キーの形（小文字・数字・ . _ で . を含む）だけ拾う（`t("x")` という別の物を拾わない）
                    if key.contains('.') && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_') {
                        out.push(key.to_owned());
                    }
                }
            }
            from = at + pat.len();
        }
    }
    out
}

#[test]
fn every_key_used_in_the_source_is_in_the_table() {
    let table: BTreeSet<&str> = pc_core::i18n::TABLE.iter().map(|(k, _, _)| *k).collect();
    let mut missing = Vec::new();
    for (path, src) in sources() {
        // 試験の中（`#[cfg(test)]` から後ろ）は見ない
        let body = src.split("\n#[cfg(test)]").next().unwrap_or(&src);
        for k in used_keys(body) {
            if !table.contains(k.as_str()) {
                missing.push(format!("{}: {k}", path.display()));
            }
        }
    }
    assert!(missing.is_empty(), "表に無いキー:\n{}", missing.join("\n"));
}

/// 実行中に組むキー（`format!("theme.{key}")` など）の頭。この頭のキーは、ソースに全文が無くてよい。
const DYNAMIC_PREFIXES: [&str; 2] = ["theme.", "skin."];

#[test]
fn every_key_in_the_table_is_used_somewhere() {
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (_, src) in sources() {
        used.extend(used_keys(&src));
        // 呼びの形でなく、キーの字だけが `"…"` で書いてある物（`match` の腕で選ぶキーなど）も使われている物とする
        for part in src.split('"').skip(1).step_by(2) {
            if part.contains('.') && !part.starts_with('.') && !part.ends_with('.') && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_') {
                used.insert(part.to_owned());
            }
        }
    }
    let unused: Vec<&str> = pc_core::i18n::TABLE
        .iter()
        .map(|(k, _, _)| *k)
        .filter(|k| !k.strip_suffix(".one").is_some_and(|b| used.contains(b)))
        .filter(|k| !used.contains(*k) && !DYNAMIC_PREFIXES.iter().any(|p| k.starts_with(p)))
        .collect();
    assert!(unused.is_empty(), "使われていないキー:\n{}", unused.join("\n"));
}

// ---------------------------------------------------------------- 段3: 画面の字に日本語が残っていない事の機械の確かめ
//
// ソース（app/src・core/src の本体。試験の部分は見ない）の文字列のうち、ひらがな・カタカナ・漢字を含む物は、画面に出る字なら表（`t("キー")`）に寄っているはず。
// 残る物は下の `ALLOWED` に理由つきで書く（書いていない物が1つでもあれば落ちる）。
// 数えない物: 会話の中身・題・PC の名前・サーバーから来る字／コンソールや診断の出力（`println!`・`eprintln!`・`writeln!`・`panic!`・`expect(`・`assert`）／
// 句読点・記号だけの区切り（「・」「（」等・かな・漢字を含まない物）。

/// ひらがな・カタカナ（「・」は記号なので除く）・漢字・半角カナ。
fn is_japanese(c: char) -> bool {
    matches!(c as u32, 0x3041..=0x30fa | 0x30fc..=0x30ff | 0x3400..=0x9fff | 0xff66..=0xff9f)
}

/// 日本語が残っていてよい行（ファイルの道の終わり・行に含まれる字・理由）。字は空なら、そのファイルの全部。
const ALLOWED: &[(&str, &str, &str)] = &[
    ("app/src/rawkeys/trace.rs", "", "試しの道具（spike-rawkeys）の記録の字。機能 `ime-trace` と試験だけで組み、配る exe には入らない"),
    ("app/src/fake.rs", "","偽の見本データ＝受け口が返す物（会話の題・やり取りの文・PC の名前・使用量の枠の名前・結果の帯）を真似た会話の中身の見本。画面の部品の字は無い"),
    ("app/src/ui/screen_input.rs", "if on { \"あ\" } else { \"A\" }", "日本語入力の入切の印（Windows のタスクバーと同じ字・言葉に依らない）"),
    ("app/src/bridge/attach.rs", "pub const PREFIX", "会話へ送る文の頭（会話の中身・スマホと同じ形で AI が読む）"),
    ("core/src/proto/send.rs", "pub const ATTACH_PREFIX", "会話へ送る文の頭（会話の中身・スマホと同じ形で AI が読む）"),
    ("app/src/ui/cards.rs", "RULE_HEAD", "受け口が「この会話の間は許可」で覚える内容の前に足す区切りの字（読み分け・出す字は表の cards.session_rules）"),
    ("app/src/ui/cards.rs", "（以下 ", "受け口が中身を切った時の日本語の印「（以下 N 字省略）」を読み分ける判定（出す注意は表の cards.omitted）"),
    ("app/src/ui/cards.rs", "starts_with(\" 字省略\")", "同じ印の後ろ側の読み分け（画面には出ない）"),
    ("app/src/bridge/conv.rs", "から引き継ぎ","引き継ぎで新しい会話へ送る文の頭（会話の中身）"),
    ("app/src/bridge/conv.rs", "元の会話の最後の依頼", "引き継ぎで新しい会話へ送る文（会話の中身）"),
    ("app/src/bridge/conv.rs", "AI の最後の文", "引き継ぎで新しい会話へ送る文（会話の中身）"),
    ("app/src/model.rs", "after.starts_with(\"時間\")", "受け口が返す日本語の枠の名前を English へ訳す時の読み分け（ja_win_en・出す字は表の usage.*）"),
    ("app/src/model.rs", "after.starts_with(\"日間\")", "受け口が返す日本語の枠の名前を English へ訳す時の読み分け（ja_win_en・出す字は表の usage.*）"),
    ("app/src/model.rs", "rest.starts_with(\"（週）\")", "受け口が返す日本語の枠の名前を English へ訳す時の読み分け（ja_win_en・出す字は表の usage.*）"),
    ("app/src/model.rs", "strip_suffix(\"（週）\")", "受け口が返すモデル名つきの週の枠を読み分ける判定（名前だけを出す・画面には出ない）"),
    ("app/src/bridge/pc.rs", "pub const DEFAULT_MODEL", "選びの値（保存した値・受け口の値と取り違えないため訳さない）。画面の字は新しい会話の `model_text` が表から出す"),
    ("app/src/model.rs", "\"外部\"", "受け口が返す枠の名前の持ち主を読み分ける判定（画面には出ない）"),
    ("app/src/model.rs", "\"時点\"", "受け口が返す枠の名前の「（… 時点）」を読み分ける判定（画面には出ない）"),
    ("app/src/ui/when.rs", "WEEKDAYS_JA", "日本語の時だけ使う曜日の表（英語は表の `date.weekday.*` を使う）"),
    ("core/src/enroll.rs", "Captured(<隠す>", "Debug の出力（鍵を隠す印・画面には出ない）"),
    ("core/src/screen.rs", "label: \"", "配色の名前の既定（画面は表の `theme.<key>` を引く）"),
    ("core/src/tool_run.rs", "", "日本語の見出しの組み立て（英語は同じ関数の先で `sentence_en` が組む＝この道は日本語の時だけ通る）"),
];

/// ソースの道（`app/src/…`・`core/src/…`）。
fn rel_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/").replace("../", "");
    if rel.starts_with("src/") { format!("app/{rel}") } else { rel }
}

/// ソースの文字列のうち日本語を含む物を（行番号・その行の字・文字列）で返す。コメント・文字・生の文字列も読み分ける。
fn japanese_literals(src: &str) -> Vec<(usize, String, String)> {
    let chars: Vec<char> = src.chars().collect();
    let lines: Vec<&str> = src.lines().collect();
    let (mut i, mut line, mut out) = (0usize, 1usize, Vec::new());
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match (c, next) {
            ('\n', _) => {
                line += 1;
                i += 1;
            }
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                let mut depth = 1;
                i += 2;
                while i < chars.len() && depth > 0 {
                    match (chars[i], chars.get(i + 1).copied()) {
                        ('/', Some('*')) => {
                            depth += 1;
                            i += 2;
                        }
                        ('*', Some('/')) => {
                            depth -= 1;
                            i += 2;
                        }
                        ('\n', _) => {
                            line += 1;
                            i += 1;
                        }
                        _ => i += 1,
                    }
                }
            }
            ('\'', _) => {
                // 文字（'a'・'\n'・'・'）か、寿命（'a）か。閉じる ' が 1 字（か \ の 2 字）の先にあれば文字
                let close = if next == Some('\\') { chars.get(i + 3).copied() } else { chars.get(i + 2).copied() };
                if close == Some('\'') {
                    i += if next == Some('\\') { 4 } else { 3 };
                } else if next == Some('\\') {
                    // '\u{...}'
                    let mut j = i + 2;
                    while j < chars.len() && chars[j] != '\'' && chars[j] != '\n' {
                        j += 1;
                    }
                    i = j + 1;
                } else {
                    i += 1;
                }
            }
            ('r', Some('"' | '#')) if i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') => {
                // 生の文字列 r"…"・r#"…"#
                let mut j = i + 1;
                let mut hashes = 0;
                while chars.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if chars.get(j) != Some(&'"') {
                    i += 1;
                    continue;
                }
                let start_line = line;
                j += 1;
                let mut lit = String::new();
                loop {
                    if j >= chars.len() {
                        break;
                    }
                    if chars[j] == '"' && (0..hashes).all(|k| chars.get(j + 1 + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    if chars[j] == '\n' {
                        line += 1;
                    }
                    lit.push(chars[j]);
                    j += 1;
                }
                if lit.chars().any(is_japanese) {
                    out.push((start_line, lines.get(start_line - 1).copied().unwrap_or("").to_owned(), lit));
                }
                i = j;
            }
            ('"', _) => {
                let start_line = line;
                let mut j = i + 1;
                let mut lit = String::new();
                while j < chars.len() && chars[j] != '"' {
                    if chars[j] == '\\' {
                        lit.push(chars[j]);
                        j += 1;
                        if j < chars.len() {
                            if chars[j] == '\n' {
                                line += 1;
                            }
                            lit.push(chars[j]);
                            j += 1;
                        }
                        continue;
                    }
                    if chars[j] == '\n' {
                        line += 1;
                    }
                    lit.push(chars[j]);
                    j += 1;
                }
                if lit.chars().any(is_japanese) {
                    out.push((start_line, lines.get(start_line - 1).copied().unwrap_or("").to_owned(), lit));
                }
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// コンソール・診断の出力（画面に出ない）の行の印。
const NOT_SCREEN: [&str; 9] = ["println!(", "eprintln!(", "writeln!(", "panic!(", ".expect(", "unreachable!(", "assert", "debug_struct", "request_discard("];

/// 日本語が残っている文字列の行（理由つきの許しに無い物）を数える＝0 でなければならない。
#[test]
fn no_screen_string_keeps_japanese_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut left: Vec<String> = Vec::new();
    for (path, src) in sources() {
        let rel = rel_path(root, &path);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // 試験だけのファイル・試験の部分は見ない
        if name.starts_with("tests") || rel.contains("/tests/") {
            continue;
        }
        let body = ["\n#[cfg(test)]", "\n#[cfg(all(test", "\nmod tests {"].iter().fold(src.as_str(), |s, m| s.split(m).next().unwrap_or(s));
        for (line, text, _lit) in japanese_literals(body) {
            if NOT_SCREEN.iter().any(|p| text.contains(p)) || text.contains("layout_no_wrap(\"あ\"") {
                continue;
            }
            if ALLOWED.iter().any(|(f, w, _)| rel.ends_with(f) && (w.is_empty() || text.contains(w))) {
                continue;
            }
            let one = format!("{rel}:{line}: {}", text.trim());
            if !left.contains(&one) {
                left.push(one);
            }
        }
    }
    assert!(left.is_empty(), "画面の字に日本語が残っている行（表へ寄せるか、理由つきで ALLOWED に書く）: {}\n{}", left.len(), left.join("\n"));
}

/// 許しの表が古くならない: 書いた許しは、まだ本当に日本語を含む行に当たっていなければならない（直した後に残さない）。
#[test]
fn every_allowed_japanese_entry_still_matches_a_line() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let all = sources();
    let mut stale = Vec::new();
    for (f, w, why) in ALLOWED {
        let hit = all.iter().any(|(path, src)| {
            let rel = rel_path(root, path);
            rel.ends_with(f) && japanese_literals(src).iter().any(|(_, text, _)| w.is_empty() || text.contains(w))
        });
        if !hit {
            stale.push(format!("{f} / {w}: {why}"));
        }
    }
    assert!(stale.is_empty(), "もう当たる行が無い許し:\n{}", stale.join("\n"));
}

/// 段2で表へ寄せた字が英語でも日本語でも出る（見本をいくつか・全部は上の走査が見る）。
#[test]
fn stage2_texts_come_out_in_both_languages() {
    use pc_core::i18n::{Lang, with_lang};
    use pc_core::proto::{FolderNameError, check_folder_name};
    use pc_core::store::StoreError;
    let before = (app::bridge::attach::say("big"), app::bridge::attach::say("down"), StoreError::NotFound.to_string(), check_folder_name("").unwrap_err().to_string());
    assert_eq!(before.1, "PC につながっていません");
    assert_eq!(before.2, "その PC の登録が無い");
    assert_eq!(before.3, "フォルダ名を入れてください");
    assert!(before.0.starts_with("大きすぎます"));
    with_lang(Lang::En, || {
        assert!(app::bridge::attach::say("big").starts_with("Too large (up to "));
        assert_eq!(app::bridge::attach::say("down"), "Not connected to the PC");
        assert_eq!(StoreError::NotFound.to_string(), "That PC isn't registered");
        assert_eq!(check_folder_name("").unwrap_err().to_string(), "Enter a folder name");
        assert_eq!(FolderNameError::TooLong.to_string(), "Folder names can be up to 100 characters");
        assert_eq!(app::bridge::attach::say("other-word"), "Couldn't send (the cause is unknown)");
    });
}
