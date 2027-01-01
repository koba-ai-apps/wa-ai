//! 手で分けるプロジェクト（`proj`・`projs`・`pj`・`pjx`・`pa`・`projd`）の読みと、命令の作り・能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const LID_B: &str = "local_0000000b-0000-4000-8000-00000000000b";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn begin_and_end_carry_the_version() {
    assert_eq!(parse("projs begin 7"), Some(Msg::ProjBegin(7)));
    assert_eq!(parse("projs end 7"), Some(Msg::ProjEnd(7)));
    for bad in ["projs begin", "projs begin x", "projs begin 7 8", "projs mid 7", "projs begin -1", "projs get 3"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn pj_reads_the_order_the_name_and_an_optional_version() {
    assert_eq!(parse(&format!("pj 0a1b2c3d 0 {}", enc("つむぎ"))), Some(Msg::ProjPj { id: "0a1b2c3d".into(), order: 0, name: "つむぎ".into(), ver: None }));
    assert_eq!(parse(&format!("pj 0a1b2c3d 12 {} 9", enc("Koto"))), Some(Msg::ProjPj { id: "0a1b2c3d".into(), order: 12, name: "Koto".into(), ver: Some(9) }));
    // 形の外（番号・順・名前の字・欄の数）は読み捨てる
    let n = enc("x");
    for bad in [
        format!("pj {n}"),
        format!("pj 0a1b2c3d {n}"),
        format!("pj bad!id 0 {n}"),
        format!("pj 0a1b2c3d x {n}"),
        format!("pj 0a1b2c3d 0 {}", "A".repeat(401)),
        format!("pj 0a1b2c3d 0 {n} 1 2"),
        "pj 0a1b2c3d 0 .".to_owned(),
        format!("pj 0a1b2c3d 0 {}", enc("a\u{200b}b")), // 掃除で変わる名前（書式の字）は偽物
        format!("pj 0a1b2c3d 0 {}", enc("a\nb")),
        format!("pj 0a1b2c3d 0 {}", enc(" x")), // 前後の空白はサーバーが落とした後の名前だけ
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn pjx_and_pa_read_the_optional_version_and_the_unclassified_dash() {
    assert_eq!(parse("pjx 0a1b2c3d"), Some(Msg::ProjPjx { id: "0a1b2c3d".into(), ver: None }));
    assert_eq!(parse("pjx 0a1b2c3d 4"), Some(Msg::ProjPjx { id: "0a1b2c3d".into(), ver: Some(4) }));
    assert_eq!(parse(&format!("pa {LID_A} 0a1b2c3d")), Some(Msg::ProjPa { lid: LID_A.into(), pid: Some("0a1b2c3d".into()), ver: None }));
    assert_eq!(parse(&format!("pa {LID_A} 0a1b2c3d 5")), Some(Msg::ProjPa { lid: LID_A.into(), pid: Some("0a1b2c3d".into()), ver: Some(5) }));
    assert_eq!(parse(&format!("pa {LID_A} -")), Some(Msg::ProjPa { lid: LID_A.into(), pid: None, ver: None }), "版のない - ＝一覧に出た会話の今の値（未分類）");
    assert_eq!(parse(&format!("pa {LID_A} - 6")), Some(Msg::ProjPa { lid: LID_A.into(), pid: None, ver: Some(6) }));
    for bad in ["pjx", "pjx a b c", "pjx bad!id", "pa", "pa local_bad x", &format!("pa {LID_A}"), &format!("pa {LID_A} bad!id"), &format!("pa {LID_A} x 1 2")] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn projd_reads_the_word_and_the_id() {
    assert_eq!(parse("projd 3 ok"), Some(Msg::ProjDone { n: 3, word: ProjWord::Ok, id: None }));
    assert_eq!(parse("projd 3 ok 0a1b2c3d"), Some(Msg::ProjDone { n: 3, word: ProjWord::Ok, id: Some("0a1b2c3d".into()) }));
    assert_eq!(parse("projd 4 same 0a1b2c3d"), Some(Msg::ProjDone { n: 4, word: ProjWord::Same, id: Some("0a1b2c3d".into()) }));
    for (w, e) in [("limit", ProjWord::Limit), ("gone", ProjWord::Gone), ("bad", ProjWord::Bad)] {
        assert_eq!(parse(&format!("projd 9 {w}")), Some(Msg::ProjDone { n: 9, word: e, id: None }));
    }
    for bad in ["projd", "projd 3", "projd x ok", "projd 3 maybe", "projd 3 ok a b", "projd 1234567890 ok", "projd 3 ok bad!id"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn names_are_cleaned_like_the_receiver_and_cut_to_40_characters() {
    assert_eq!(proj_clean_name("  つむぎ  ").as_deref(), Some("つむぎ"));
    assert_eq!(proj_clean_name("a\u{200b}b\tc\n").as_deref(), Some("abc"), "制御・書式の字は消す（受け口の lg_clean と同じ）");
    assert_eq!(proj_clean_name("a\u{2028}b").as_deref(), Some("ab"));
    assert_eq!(proj_clean_name("a  b").as_deref(), Some("a  b"), "中の空白は触らない");
    assert_eq!(proj_clean_name("   "), None);
    assert_eq!(proj_clean_name("\n\t"), None);
    assert!(proj_clean_name(&"あ".repeat(40)).is_some());
    assert_eq!(proj_clean_name(&"あ".repeat(41)), None, "40 字まで");
    assert!(proj_clean_name(&"😀".repeat(40)).is_some(), "字数はコードポイント");
    assert_eq!(proj_key("  Koto "), proj_key("koto"), "大文字小文字・前後の空白を区別しない");
    assert_ne!(proj_key("Koto"), proj_key("Tact2"));
}

#[test]
fn commands_are_built_in_the_receivers_shape() {
    let n = enc("つむぎ");
    assert_eq!(cmd_proj_new(1, " つむぎ ", None).unwrap(), format!("proj 1 new {n}"));
    assert_eq!(cmd_proj_new(2, "つむぎ", Some(LID_A)).unwrap(), format!("proj 2 new {n} {LID_A}"));
    assert_eq!(cmd_proj_ren(3, "0a1b2c3d", "つむぎ").unwrap(), format!("proj 3 ren 0a1b2c3d {n}"));
    assert_eq!(cmd_proj_shift(4, "0a1b2c3d", true).unwrap(), "proj 4 up 0a1b2c3d");
    assert_eq!(cmd_proj_shift(5, "0a1b2c3d", false).unwrap(), "proj 5 down 0a1b2c3d");
    assert_eq!(cmd_proj_del(6, "0a1b2c3d").unwrap(), "proj 6 del 0a1b2c3d");
    assert_eq!(cmd_proj_move(7, LID_A, Some("0a1b2c3d")).unwrap(), format!("proj 7 move {LID_A} 0a1b2c3d"));
    assert_eq!(cmd_proj_move(8, LID_A, None).unwrap(), format!("proj 8 move {LID_A} -"), "- ＝未分類へ戻す");
    assert_eq!(cmd_proj_moveto(9, LID_B, "むす日").unwrap(), format!("proj 9 moveto {LID_B} {}", enc("むす日")));
    // 形の外は作らない（送るとサーバーは接続ごと切る）
    assert_eq!(cmd_proj_new(1, "   ", None), Err(CmdError::BadName));
    assert_eq!(cmd_proj_new(1, &"あ".repeat(41), None), Err(CmdError::BadName));
    assert_eq!(cmd_proj_new(0, "x", None), Err(CmdError::BadId), "番号は 1 から");
    assert_eq!(cmd_proj_new(1_000_000_000, "x", None), Err(CmdError::BadId), "10 桁");
    assert_eq!(cmd_proj_new(1, "x", Some("local_bad")), Err(CmdError::BadId));
    assert_eq!(cmd_proj_ren(1, "bad id", "x"), Err(CmdError::BadId));
    assert_eq!(cmd_proj_move(1, "x", None), Err(CmdError::BadId));
    assert_eq!(cmd_proj_moveto(1, LID_A, ""), Err(CmdError::BadName));
}

#[test]
fn only_a_receiver_that_says_proj_gets_proj_commands_and_only_in_its_shape() {
    let old = caps("conv convsay sessions");
    let new = caps("conv convsay proj");
    let no_conv = caps("proj");
    assert!(new.can_proj() && !old.can_proj() && !no_conv.can_proj(), "会話の板が要る");
    for line in ["proj 1", "proj 0", "projs get", &cmd_proj_new(1, "x", None).unwrap(), &cmd_proj_move(2, LID_A, None).unwrap(), &cmd_proj_shift(3, "0a1b2c3d", true).unwrap()] {
        assert!(new.allows(line), "{line}");
        assert!(!old.allows(line), "古い受け口へは送らない: {line}");
    }
    // 形の外は新しいサーバーにも送らない
    for bad in ["proj", "proj 2", "proj x new a", "proj 1 new", "proj 1 new a b c", "proj 1 ren x", "proj 1 up", "proj 1 move local_bad -", "proj 1 bogus a", "projs", "projs all", "proj 1234567890 del x"] {
        assert!(!new.allows(bad), "{bad}");
    }
}

/// 並べ替え（サーバー・caps `projo`）: 形は `proj <n> order <版> <id,…>`・言うサーバーにだけ送る・形の外は作らない。
#[test]
fn the_order_command_is_built_in_the_receivers_shape_and_only_a_projo_receiver_gets_it() {
    let ids = ["0a1b2c3d".to_owned(), "0a1b2c3e".to_owned()];
    let line = cmd_proj_order(4, 12, &ids).unwrap();
    assert_eq!(line, "proj 4 order 12 0a1b2c3d,0a1b2c3e");
    assert_eq!(cmd_proj_order(0, 1, &ids), Err(CmdError::BadId), "番号は 1 から");
    assert_eq!(cmd_proj_order(1, 1, &[]), Err(CmdError::BadId), "空は送らない");
    assert_eq!(cmd_proj_order(1, 1, &["bad id".to_owned()]), Err(CmdError::BadId));
    assert_eq!(cmd_proj_order(1, 1, &vec!["a".to_owned(); PROJ_MAX + 1]), Err(CmdError::BadId), "100 個まで");
    let without = caps("conv convsay proj");
    let with = caps("conv convsay proj projo");
    assert!(with.can_proj_order() && !without.can_proj_order() && !caps("conv convsay projo").can_proj_order(), "proj も要る");
    assert!(with.allows(&line) && !without.allows(&line), "言わない受け口へは送らない（知らない形で接続ごと切られる）");
    // 今の命令は projo が無くても通る・形の外の order は通さない
    assert!(without.allows(&cmd_proj_shift(3, "0a1b2c3d", true).unwrap()));
    for bad in ["proj 1 order", "proj 1 order 2", "proj 1 order x a", "proj 1 order 2 a,,b", "proj 1 order 2 a b"] {
        assert!(!with.allows(bad), "{bad}");
    }
}

#[test]
fn can_has_the_proj_word_and_ignores_the_order() {
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} send,files,sug,proj")) else { panic!() };
    assert!(can.send && can.files && can.sug && can.proj && !can.slash);
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} send")) else { panic!() };
    assert!(!can.proj, "来なかった語は偽（古い受け口の札は「プロジェクトへ移動」が灰色）");
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} proj,send")) else { panic!() };
    assert!(can.proj && can.send);
}

#[test]
fn a_sessions_line_may_carry_the_conversations_added_outside_the_limits() {
    // proj 1 を言った接続の一覧は 64 本（SESSIONS_MAX）を越えうる（最大 64＋200 本）
    let item = |i: usize| format!("local_{i:08x}-0000-4000-8000-{i:012x},{},1796871000000,-,-,claude", enc("会話"));
    let line = |n: usize| format!("sessions {}", (0..n).map(item).collect::<Vec<_>>().join(" "));
    for n in [64, 65, 264] {
        let Some(Msg::Sessions(v)) = parse(&line(n)) else { panic!("{n} 本が読めない") };
        assert_eq!(v.len(), n);
    }
    assert_eq!(parse(&line(301)), None, "上限（300）を越える一覧は偽物として捨てる");
}
