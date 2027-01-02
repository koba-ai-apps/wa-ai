//! PC のターミナルの口（サーバー・caps `term2`）の行の作りと読みの試験（入出力なし）。

use super::*;

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

fn dec(line: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(line.rsplit(' ').next().unwrap()).unwrap()
}

#[test]
fn lines_have_the_server_shape() {
    assert_eq!(cmd_tnew(1, 80, 30).unwrap(), "tnew 1 - 80 30");
    assert_eq!(cmd_tnew(7, 0, 999).unwrap(), "tnew 7 - 1 200", "列・行は範囲に収める");
    assert_eq!(cmd_tsize(1, 600, 0).unwrap(), "tsize 1 500 1");
    assert_eq!(cmd_tclose(3).unwrap(), "tclose 3");
    assert_eq!(dec(&cmd_tctrl_c(1).unwrap()), vec![3u8], "Ctrl+C は \\x03");
    for bad in [cmd_tnew(0, 80, 24), cmd_tclose(1_000_000_000), cmd_tctrl_c(0)] {
        assert_eq!(bad, Err(CmdError::BadId));
    }
}

#[test]
fn tin_adds_enter_and_splits_at_4096_without_cutting_utf8() {
    let one = cmd_tin(1, "Get-Date", true).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(dec(&one[0]), b"Get-Date\r".to_vec());
    assert_eq!(cmd_tin(1, "", false), Err(CmdError::Empty));
    assert_eq!(dec(&cmd_tin(1, "", true).unwrap()[0]), b"\r".to_vec(), "空でも Enter だけは送れる");
    // 3 バイトの字を 4096 を跨ぐように並べる
    let text = format!("a{}", "あ".repeat(2000));
    let parts = cmd_tin(2, &text, true).unwrap();
    assert!(parts.len() >= 2);
    let mut all = Vec::new();
    for p in &parts {
        assert!(p.starts_with("tin 2 "));
        let b = dec(p);
        assert!(!b.is_empty() && b.len() <= TTY_IN_MAX);
        assert!(std::str::from_utf8(&b).is_ok(), "字の途中で切らない");
        assert!(p.len() < 8192, "Link の 1 行の上限に収まる");
        all.extend(b);
    }
    assert_eq!(all, format!("{text}\r").into_bytes());
}

#[test]
fn server_lines_are_read() {
    assert_eq!(parse("tok 1 conpty"), Some(Msg::TtyOk { num: 1, how: "conpty".into() }));
    assert_eq!(parse("terr 2 off"), Some(Msg::TtyErr { num: 2, word: "off".into() }));
    assert_eq!(parse(&format!("tout 1 {}", URL_SAFE_NO_PAD.encode(b"\x1b[32mhi\r\n"))), Some(Msg::TtyOut { num: 1, data: b"\x1b[32mhi\r\n".to_vec() }));
    assert_eq!(parse("tout 1 "), Some(Msg::TtyOut { num: 1, data: vec![] }));
    assert_eq!(parse("tend 1 7"), Some(Msg::TtyEnd { num: 1, code: 7 }));
    assert_eq!(parse("tend 1 -2"), Some(Msg::TtyEnd { num: 1, code: -2 }));
    for bad in ["tok 1", "tok x conpty", "tok 1 CONPTY", "terr 1 off x", "tout 1 a+b", "tend 1 x", "tend 1 -", "tend 1 12345678901", "tok 1234567890 conpty", "tout 1 =="] {
        assert_eq!(parse(bad), None, "{bad}");
    }
    assert_eq!(parse(&format!("tout 1 {}", "A".repeat(8193))), None, "長すぎる行は捨てる");
}

#[test]
fn commands_only_to_a_server_that_says_term2() {
    let c = caps("conv convsay term2");
    assert!(c.can_term2());
    for l in ["tnew 1 - 80 24", "tin 1 AA", "tsize 1 80 24", "tclose 1"] {
        assert!(c.allows(l), "{l}");
        assert!(!caps("conv convsay").allows(l), "言わない受け口へは送らない: {l}");
        assert!(!Caps::default().allows(l));
    }
    assert!(!caps("conv convsay").can_term2());
    // tok・terr・tout・tend はサーバーから来る行
    for l in ["tok 1 conpty", "terr 1 off", "tout 1 AA", "tend 1 0"] {
        assert!(!c.allows(l), "{l}");
    }
}
