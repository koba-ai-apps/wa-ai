//! 会話を PC の画面のターミナルのウィンドウで開く（caps `topen`・`topen` → `topened`）の行の読み・作り・能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn topen_command_checks_the_lid() {
    assert_eq!(cmd_topen(LID_A, false).unwrap(), format!("topen {LID_A} auto"));
    assert_eq!(cmd_topen(LID_A, true).unwrap(), format!("topen {LID_A} fork"));
    for bad in ["", "local_1", "local_0000000a-0000-4000-8000-00000000000a x"] {
        assert_eq!(cmd_topen(bad, false), Err(CmdError::BadId), "{bad:?}");
    }
}

#[test]
fn topened_line() {
    assert_eq!(
        parse(&format!("topened {LID_A} ok attach")),
        Some(Msg::Topened { lid: LID_A.into(), word: "ok".into(), how: Some("attach".into()) })
    );
    assert_eq!(parse(&format!("topened {LID_A} nocli -")), Some(Msg::Topened { lid: LID_A.into(), word: "nocli".into(), how: None }));
    for bad in [format!("topened {LID_A} ok"), format!("topened {LID_A} OK fork"), format!("topened {LID_A} ok open"), "topened local_1 ok fork".to_owned()] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn only_a_receiver_that_says_topen_gets_it() {
    let line = format!("topen {LID_A} auto");
    assert!(!caps("conv").can_topen() && !caps("conv").allows(&line), "言わない受け口へは送らない（知らない命令で切られる）");
    assert!(!caps("topen").can_topen(), "会話の板の無い受け口");
    let c = caps("conv topen");
    assert!(c.can_topen() && c.allows(&line));
    assert!(!c.allows(&format!("topen {LID_A}")), "形の違う行は送らない");
}
