//! 右のサイドバーの行（ctx・todo・term・サーバー）の読みと能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn ctx_line() {
    assert_eq!(parse(&format!("ctx {LID_A} 118400 200000")), Some(Msg::Ctx(SideCtx { lid: LID_A.into(), used: 118_400, window: Some(200_000), basis: Default::default() })));
    assert_eq!(parse(&format!("ctx {LID_A} 5 -")), Some(Msg::Ctx(SideCtx { lid: LID_A.into(), used: 5, window: None, basis: Default::default() })), "窓が - ＝数だけ");
    assert!(matches!(parse(&format!("ctx {LID_A} 5 0")), Some(Msg::Ctx(SideCtx { window: None, .. }))), "窓 0 は％を出さない");
    for bad in [
        format!("ctx {LID_A} 5"),
        format!("ctx {LID_A} 5 6 7"),
        format!("ctx {LID_A} -1 100"),
        format!("ctx {LID_A} x 100"),
        format!("ctx {LID_A} 5 y"),
        format!("ctx {LID_A} 1234567890123456789 -"),
        "ctx local_bad 5 -".to_string(),
        format!("ctx {} 5 -", LID_A.to_uppercase()),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn todo_line() {
    let json = r#"[{"t":"調べる","s":"completed"},{"t":"直す","s":"in_progress"},{"t":"試す","s":"pending"}]"#;
    let Some(Msg::Todo { lid, items }) = parse(&format!("todo {LID_A} {}", enc(json))) else { panic!("読めない") };
    assert_eq!(lid, LID_A);
    assert_eq!(
        items,
        vec![
            TodoItem { text: "調べる".into(), state: TodoState::Completed },
            TodoItem { text: "直す".into(), state: TodoState::InProgress },
            TodoItem { text: "試す".into(), state: TodoState::Pending },
        ]
    );
    // 空の配列＝無い（前の物を消す）
    assert_eq!(parse(&format!("todo {LID_A} {}", enc("[]"))), Some(Msg::Todo { lid: LID_A.into(), items: vec![] }));
    // 形の合わない 1 つ（知らない状態・字が無い・字でない・objectでない）は捨てて残りは読む・知らない欄は読み飛ばす
    let mixed = r#"[{"t":"a","s":"done"},{"t":"","s":"pending"},{"t":5,"s":"pending"},"x",{"t":"ok","s":"pending","extra":1}]"#;
    let Some(Msg::Todo { items, .. }) = parse(&format!("todo {LID_A} {}", enc(mixed))) else { panic!() };
    assert_eq!(items, vec![TodoItem { text: "ok".into(), state: TodoState::Pending }]);
    // 字の掃除: 制御の字・向きの字・幅の無い字は消し、空白は 1 つに
    let (rlo, zw) = ('\u{202e}', '\u{200b}');
    let dirty = format!(r#"[{{"t":"a{rlo}b{zw}c\n\td  e\u0007","s":"pending"}}]"#);
    let Some(Msg::Todo { items, .. }) = parse(&format!("todo {LID_A} {}", enc(&dirty))) else { panic!() };
    assert_eq!(items[0].text, "abc d e");
    // 数の上限・字の上限
    let many = format!("[{}]", (0..60).map(|i| format!(r#"{{"t":"t{i}","s":"pending"}}"#)).collect::<Vec<_>>().join(","));
    let Some(Msg::Todo { items, .. }) = parse(&format!("todo {LID_A} {}", enc(&many))) else { panic!() };
    assert_eq!(items.len(), TODO_MAX);
    let long = format!(r#"[{{"t":"{}","s":"pending"}}]"#, "あ".repeat(300));
    let Some(Msg::Todo { items, .. }) = parse(&format!("todo {LID_A} {}", enc(&long))) else { panic!() };
    assert_eq!(items[0].text.chars().count(), TODO_TEXT_MAX + 1, "200 字＋…");
    assert!(items[0].text.ends_with('…'));
}

#[test]
fn todo_bad_lines_are_dropped() {
    for bad in [
        format!("todo {LID_A}"),
        format!("todo {LID_A} {} extra", enc("[]")),
        format!("todo {LID_A} ."),                                   // 空
        format!("todo {LID_A} {}", enc(r#"{"t":"x","s":"pending"}"#)), // 最上位が配列でない
        format!("todo {LID_A} {}", enc("[")),                          // 壊れた JSON
        format!("todo {LID_A} !!!"),                                   // base64 でない字
        format!("todo {LID_A} {}", "A".repeat(SIDE_B64_MAX + 1)),       // 大きすぎる
        format!("todo local_x {}", enc("[]")),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn term_line() {
    let json = r#"{"c":"cargo test","o":"ok\nall passed","ok":true,"ms":1796871600000}"#;
    assert_eq!(
        parse(&format!("term {LID_A} 7 {}", enc(json))),
        Some(Msg::Term { lid: LID_A.into(), line: TermLine { n: 7, command: "cargo test".into(), output: "ok\nall passed".into(), ok: true, ms: 1_796_871_600_000 } })
    );
    // 結果が空・失敗
    let Some(Msg::Term { line, .. }) = parse(&format!("term {LID_A} 8 {}", enc(r#"{"c":"ls","o":"","ok":false,"ms":5}"#))) else { panic!() };
    assert_eq!((line.output.as_str(), line.ok, line.n), ("", false, 8));
    // 掃除: 命令は 1 行に・結果は改行を残して制御の字と向きの字を消す・CRLF は LF
    let (rlo, zw) = ('\u{202e}', '\u{200b}');
    let dirty = format!(r#"{{"c":"echo {rlo}a\n b","o":"x\r\ny\u0000{zw}z\u001b[0m\r\n\r\n","ok":true,"ms":1}}"#);
    let Some(Msg::Term { line, .. }) = parse(&format!("term {LID_A} 9 {}", enc(&dirty))) else { panic!() };
    assert_eq!(line.command, "echo a b");
    assert_eq!(line.output, "x\nyz[0m");
    // 結果の字の上限
    let big = format!(r#"{{"c":"x","o":"{}","ok":true,"ms":1}}"#, "a".repeat(TERM_OUT_MAX + 100));
    let Some(Msg::Term { line, .. }) = parse(&format!("term {LID_A} 10 {}", enc(&big))) else { panic!() };
    assert_eq!(line.output.chars().count(), TERM_OUT_MAX + 1);
}

#[test]
fn term_bad_lines_are_dropped() {
    let ok = r#"{"c":"ls","o":"","ok":true,"ms":1}"#;
    for bad in [
        format!("term {LID_A} {}", enc(ok)),                                         // 番が無い
        format!("term {LID_A} x {}", enc(ok)),
        format!("term {LID_A} 1 {}", enc(r#"[1]"#)),                                  // object でない
        format!("term {LID_A} 1 {}", enc(r#"{"o":"","ok":true,"ms":1}"#)),            // c が無い
        format!("term {LID_A} 1 {}", enc(r#"{"c":"","o":"","ok":true,"ms":1}"#)),     // c が空
        format!("term {LID_A} 1 {}", enc(&format!(r#"{{"c":"{}","o":"","ok":true,"ms":1}}"#, '\u{202e}'))), // 掃除して空
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","ok":true,"ms":1}"#)),          // o が無い
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","o":1,"ok":true,"ms":1}"#)),
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","o":"","ok":"yes","ms":1}"#)),  // ok が真偽でない
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","o":"","ok":true,"ms":-1}"#)),  // ms が負
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","o":"","ok":true,"ms":1.5}"#)),
        format!("term {LID_A} 1 {}", enc(r#"{"c":"ls","o":"","ok":true}"#)),          // ms が無い
        format!("term {LID_A} 1 {}", "B".repeat(SIDE_B64_MAX + 1)),                    // 大きすぎる
        format!("term local_x 1 {}", enc(ok)),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

/// ctx の広い形 `ctx <lid> <使った|-> <窓|-> <x|e|->`。
#[test]
fn wide_ctx_line_carries_the_window_certainty_and_unknown_used() {
    let ctx = |used: u64, window: Option<u64>, basis: CtxBasis| Some(Msg::Ctx(SideCtx { lid: LID_A.into(), used, window, basis }));
    assert_eq!(parse(&format!("ctx {LID_A} 118400 200000 x")), ctx(118_400, Some(200_000), CtxBasis::Exact));
    assert_eq!(parse(&format!("ctx {LID_A} 118400 200000 e")), ctx(118_400, Some(200_000), CtxBasis::Estimated), "窓は推定");
    assert_eq!(parse(&format!("ctx {LID_A} 5 - -")), ctx(5, None, CtxBasis::Exact), "窓なし＝数だけ");
    assert_eq!(parse(&format!("ctx {LID_A} 5 - e")), ctx(5, None, CtxBasis::Exact), "窓が無ければ推定の印は無い");
    assert_eq!(parse(&format!("ctx {LID_A} - - -")), ctx(0, None, CtxBasis::UsedUnknown), "圧縮の直後＝使った量が不明");
    assert_eq!(parse(&format!("ctx {LID_A} - 200000 e")), ctx(0, Some(200_000), CtxBasis::UsedUnknown));
    for bad in [format!("ctx {LID_A} 5 6 y"), format!("ctx {LID_A} x 6 x"), format!("ctx {LID_A} 5 6 x x"), format!("ctx {LID_A} - 6")] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

/// `side 2` は caps に ctxu があるサーバーへだけ（言わない古いサーバーは `side 1` のまま）。
#[test]
fn side_2_needs_the_ctxu_caps_word() {
    assert_eq!(cmd_side_wide(), "side 2");
    assert!(caps("conv convsay side ctxu").can_ctxu());
    assert!(!caps("conv convsay side").can_ctxu() && !caps("conv convsay ctxu").can_ctxu() && !Caps::default().can_ctxu());
    let c = caps("conv convsay side ctxu");
    assert!(c.allows("side 2") && c.allows("side 1") && c.allows("side 0"));
    assert!(!caps("conv convsay side").allows("side 2"), "ctxu が無い受け口へ side 2 は送らない");
}

#[test]
fn side_needs_the_caps_word_and_the_side_command_is_gated() {
    assert!(caps("conv convsay side").can_side());
    assert!(!caps("conv convsay").can_side(), "side が無い受け口＝今どおり空");
    assert!(!caps("side").can_side(), "会話の板が無ければ出ない");
    assert!(!Caps::default().can_side());
    // `side 1|0` は caps に side がある時だけ送れる（知らない命令は接続ごと切られる）
    assert_eq!((cmd_side(true), cmd_side(false)), ("side 1".to_string(), "side 0".to_string()));
    let c = caps("conv convsay side");
    assert!(c.allows("side 1") && c.allows("side 0"));
    assert!(!c.allows("side") && !c.allows("side 2") && !c.allows("side x"), "形の違う side は送らない");
    assert!(!caps("conv convsay").allows("side 1") && !Caps::default().allows("side 1") && !caps("side").allows("side 1"));
    // ctx・todo・term はサーバーから来る行で、こちらから送る命令ではない
    for l in ["ctx", "todo", "term"] {
        assert!(!c.allows(l), "{l}");
    }
}
