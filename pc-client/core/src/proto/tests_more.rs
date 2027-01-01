//! 会話の前の方を読む（caps `cmore`・`cmore` → `cbo`…・`cme`）の行の読み・作り・能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn older_block_line() {
    assert_eq!(
        parse(&format!("cbo 3 -79 u 1765400000000 {}", enc("前の発言"))),
        Some(Msg::Older(OlderBlock { epoch: 3, seq: -79, kind: BlockKind::User, ms: 1_765_400_000_000, text: "前の発言".into() }))
    );
    assert!(matches!(parse(&format!("cbo 3 0 t 1 {}", enc("Read\tb.md"))), Some(Msg::Older(OlderBlock { seq: 0, kind: BlockKind::Tool, .. }))), "通し 0 も読む");
    assert!(matches!(parse(&format!("cbo 3 12 a 1 {}", enc("x"))), Some(Msg::Older(OlderBlock { seq: 12, .. }))), "正の通しも読む（送り直し）");
    for bad in [
        format!("cbo 3 -79 n 1 {}", enc("知らせ")),
        format!("cbo 3 -79 o 1 {}", enc("物")),
        format!("cbo 3 x u 1 {}", enc("x")),
        format!("cbo 3 -- u 1 {}", enc("x")),
        format!("cbo 3 -1 u -1 {}", enc("x")),
        format!("cbo x -1 u 1 {}", enc("x")),
        "cbo 3 -1 u 1".to_string(),
        format!("cbo 3 -1234567890123456789 u 1 {}", enc("x")),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
    assert_eq!(parse(&format!("cb 3 -1 u 1 {}", enc("x"))), None, "流れの cb は今まで通り 0 以下を受けない");
}

#[test]
fn more_end_line() {
    assert_eq!(parse("cme 3 -79 top"), Some(Msg::MoreEnd { epoch: 3, seq: -79, word: "top".into() }));
    for w in ["more", "top", "gone", "bad", "no"] {
        assert!(matches!(parse(&format!("cme 3 1 {w}")), Some(Msg::MoreEnd { .. })), "{w}");
    }
    for bad in ["cme 3 1 what", "cme 3 1", "cme 3 x more", "cme 3 1 more x"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn cmore_command_and_caps() {
    assert_eq!(cmd_cmore(LID_A, 3, -79, 80).unwrap(), format!("cmore {LID_A} 3 -79 80"));
    assert_eq!(cmd_cmore(LID_A, 3, 1, MORE_ASK + 1), Err(CmdError::BadValue));
    assert_eq!(cmd_cmore(LID_A, 3, 1, 0), Err(CmdError::BadValue));
    assert_eq!(cmd_cmore("local_x", 3, 1, 5), Err(CmdError::BadId));
    let line = cmd_cmore(LID_A, 3, -2, 80).unwrap();
    assert!(!caps("conv").allows(&line), "cmore を言わない受け口へは送らない（知らない命令で切られる）");
    assert!(!caps("cmore").allows(&line), "conv と一緒の時だけ");
    assert!(caps("conv cmore").allows(&line));
    assert!(caps("conv cmore").can_more() && !caps("conv").can_more());
    assert!(!caps("conv cmore").allows(&format!("cmore {LID_A} 3 1")), "欄の数が違う行は送らない");
}
