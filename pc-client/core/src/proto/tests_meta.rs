//! 会話の素性（`smeta`・`sm`）の読みと能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn sm_line_reads_cwd_created_and_branch() {
    let line = format!("sm {LID_A} {} 1796871000123 {}", enc("C:/Users/x/my-tools"), enc("wt/pc-client"));
    assert_eq!(
        parse(&line),
        Some(Msg::Meta(SessionMeta { lid: LID_A.into(), cwd: Some("C:/Users/x/my-tools".into()), created: Some(1_796_871_000_123), branch: Some("wt/pc-client".into()) }))
    );
    // ホームはサーバーが生の `~` で書く（b64 で読まない）・日本語の道もそのまま
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} ~ 5 -")) else { panic!("読めない") };
    assert_eq!((m.cwd.as_deref(), m.created, m.branch), (Some("~"), Some(5), None));
    // 「~」を b64 にした字（fg）が来ても「~」として読める（昔の形）
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} {} 5 -", enc("~"))) else { panic!("読めない") };
    assert_eq!(m.cwd.as_deref(), Some("~"));
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} {} - -", enc("D:/加工/段取り表"))) else { panic!() };
    assert_eq!((m.cwd.as_deref(), m.created), (Some("D:/加工/段取り表"), None));
}

#[test]
fn sm_line_dashes_and_empty_fields_mean_unknown() {
    assert_eq!(parse(&format!("sm {LID_A} - - -")), Some(Msg::Meta(SessionMeta { lid: LID_A.into(), cwd: None, created: None, branch: None })));
    // `.`（空の字）も分からない物として扱う
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} . 7 .")) else { panic!() };
    assert_eq!((m.cwd, m.created, m.branch), (None, Some(7), None));
}

#[test]
fn sm_line_cleans_the_text_and_cuts_it() {
    // 制御の字は空白に・向きを変える字は消す
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} {} - {}", enc("a\nb\u{202e}c"), enc("x\ty"))) else { panic!() };
    assert_eq!((m.cwd.as_deref(), m.branch.as_deref()), (Some("a bc"), Some("x y")));
    // 長い道は 500 字・枝は 200 字で切る
    let Some(Msg::Meta(m)) = parse(&format!("sm {LID_A} {} - {}", enc(&"a".repeat(600)), enc(&"b".repeat(300)))) else { panic!() };
    assert_eq!((m.cwd.unwrap().chars().count(), m.branch.unwrap().chars().count()), (SM_CWD_MAX + 1, SM_BRANCH_MAX + 1), "切った印の … が付く");
}

#[test]
fn sm_line_refuses_a_wrong_shape() {
    let n = enc("x");
    for bad in [
        format!("sm {LID_A} {n} 5"),                 // 欄が足りない
        format!("sm {LID_A} {n} 5 - extra"),         // 欄が多い
        format!("sm local_bad {n} 5 -"),             // 会話の番号
        format!("sm {LID_A} *** 5 -"),               // 字の形
        format!("sm {LID_A} {n} x -"),               // 時刻
        format!("sm {LID_A} {n} -5 -"),              // 負の時刻
        format!("sm {LID_A} {n} 5 ***"),             // 枝の形
        format!("sm {LID_A} {} 5 -", "A".repeat(2401)), // 長すぎる欄は偽物
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn smeta_is_said_only_to_a_receiver_that_has_the_cap() {
    let c = caps("conv convsay smeta");
    assert!(c.can_smeta() && c.allows(CMD_SMETA));
    assert_eq!(CMD_SMETA, "smeta 1");
    // 言わないサーバーには送らない（知らない命令は接続ごと切られる）・会話のパネルが無いサーバーにも送らない
    let old = caps("conv convsay side mwatch");
    assert!(!old.can_smeta() && !old.allows(CMD_SMETA));
    assert!(!caps("smeta").can_smeta());
    // 引数は 1 だけ
    assert!(!c.allows("smeta 0") && !c.allows("smeta") && !c.allows("smeta 2"));
}

/// サーバー（pc_remote.py の `smeta_line`）が本当に作った行（固定の例）を PC 版が読む（ホームの生の `~`・日本語の道・cwd 無し）。
#[test]
fn sm_lines_made_by_the_real_receiver_are_read() {
    let home = format!("sm {LID_A} ~ 1796871000 d3QvcGMtY2xpZW50");
    let Some(Msg::Meta(m)) = parse(&home) else { panic!("ホームの行が読めない") };
    assert_eq!((m.cwd.as_deref(), m.created, m.branch.as_deref()), (Some("~"), Some(1_796_871_000), Some("wt/pc-client")));
    let jp = format!("sm {LID_A} RDov5Yqg5belL-auteWPluOCiuihqA 1796871000 d3QvcGMtY2xpZW50");
    let Some(Msg::Meta(m)) = parse(&jp) else { panic!("日本語の道の行が読めない") };
    assert_eq!(m.cwd.as_deref(), Some("D:/加工/段取り表"));
    let none = format!("sm {LID_A} - 1796871000 -");
    let Some(Msg::Meta(m)) = parse(&none) else { panic!("cwd 無しの行が読めない") };
    assert_eq!((m.cwd, m.branch), (None, None));
}
