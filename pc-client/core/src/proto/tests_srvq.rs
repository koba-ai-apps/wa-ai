//! サーバーの預かり（caps `srvq`）の行（q・qn・qed）の読み・命令の作り・能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const I1: &str = "0123456789ab";
const I2: &str = "0123456789ac";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

#[test]
fn q_line() {
    let got = parse(&format!("q {LID_A} {I1} fail 1700000000000 gone 1 {}", enc("あとで")));
    assert_eq!(
        got,
        Some(Msg::SrvQ(SrvItem { lid: LID_A.into(), id: I1.into(), state: SrvState::Failed, at: 1_700_000_000_000, why: "gone".into(), now: true, text: "あとで".into() }))
    );
    assert!(matches!(parse(&format!("q {LID_A} {I1} wait 1 - 0 {}", enc("x"))), Some(Msg::SrvQ(SrvItem { state: SrvState::Wait, now: false, .. }))));
    // 待っている訳（サーバーが待ちへ戻した時の語）も読む
    match parse(&format!("q {LID_A} {I1} wait 1 inuse 0 {}", enc("x"))) {
        Some(Msg::SrvQ(it)) => assert_eq!((it.state, it.why.as_str()), (SrvState::Wait, "inuse"), "wait の訳 inuse"),
        other => panic!("読めない: {other:?}"),
    }
    assert!(matches!(parse(&format!("q {LID_A} {I1} send 1 - 0 {}", enc("x"))), Some(Msg::SrvQ(SrvItem { state: SrvState::Sending, .. }))));
    assert!(matches!(parse(&format!("q {LID_A} {I1} hold 1 - 0 {}", enc("x"))), Some(Msg::SrvQ(SrvItem { state: SrvState::Held, .. }))), "止めた会話の預かり");
    for bad in [
        format!("q {LID_A} {I1} done 1 - 0 {}", enc("x")),
        format!("q {LID_A} zz wait 1 - 0 {}", enc("x")),
        format!("q local_bad {I1} wait 1 - 0 {}", enc("x")),
        format!("q {LID_A} {I1} wait x - 0 {}", enc("x")),
        format!("q {LID_A} {I1} wait 1 GONE 0 {}", enc("x")),
        format!("q {LID_A} {I1} wait 1 - 2 {}", enc("x")),
        format!("q {LID_A} {I1} wait 1 - 0"),
        format!("q {LID_A} {I1} wait 1 - 0 !!"),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn qn_and_qed_lines() {
    assert_eq!(parse(&format!("qn {LID_A} {I1},{I2}")), Some(Msg::SrvQList { lid: LID_A.into(), ids: vec![I1.into(), I2.into()] }));
    assert_eq!(parse(&format!("qn {LID_A} -")), Some(Msg::SrvQList { lid: LID_A.into(), ids: vec![] }), "- は空");
    assert_eq!(parse(&format!("qn {LID_A} {I1},zz")), None);
    assert_eq!(parse(&format!("qed {I1} busy")), Some(Msg::SrvQDid { id: I1.into(), word: "busy".into() }));
    assert_eq!(parse("qed zz ok"), None);
    assert_eq!(parse(&format!("qed {I1} OK")), None);
}

#[test]
fn commands_and_caps() {
    assert_eq!(cmd_srvq_ask(I1, false).unwrap(), format!("qdel {I1}"));
    assert_eq!(cmd_srvq_ask(I1, true).unwrap(), format!("qnow {I1}"));
    assert_eq!(cmd_srvq_ask("../x", false), Err(CmdError::BadId));
    assert_eq!(CMD_SRVQ, "srvq 1", "電話と同じ語");
    let old = caps("conv convsay");
    assert!(!old.can_srvq());
    for line in [CMD_SRVQ.to_string(), format!("qdel {I1}"), format!("qnow {I1}")] {
        assert!(!old.allows(&line), "srvq を言わない受け口へは送らない（知らない命令で切られる）: {line}");
    }
    let neu = caps("conv convsay srvq");
    assert!(neu.can_srvq());
    assert!(neu.allows(CMD_SRVQ) && neu.allows(&format!("qdel {I1}")) && neu.allows(&format!("qnow {I1}")));
    assert_eq!(cmd_srvq_go(I1).unwrap(), format!("qgo {I1}"));
    assert!(neu.allows(&cmd_srvq_go(I1).unwrap()) && !old.allows(&cmd_srvq_go(I1).unwrap()));
    assert_eq!(cmd_srvq_go("x"), Err(CmdError::BadId));
    assert_eq!(cmd_srvq_stop(I1).unwrap(), format!("qstop {I1}"));
    assert!(neu.allows(&cmd_srvq_stop(I1).unwrap()) && !old.allows(&cmd_srvq_stop(I1).unwrap()), "srvq を言わない受け口へは qstop も送らない");
    assert_eq!(cmd_srvq_stop("x"), Err(CmdError::BadId));
    assert!(!neu.allows("srvq 0") && !neu.allows("qdel zz") && !neu.allows(&format!("qdel {I1} x")), "形の外は送らない");
    assert!(!caps("conv srvq").can_srvq(), "打てない受け口（会話の板だけ）は使わない");
}

#[test]
fn qfail_note() {
    let got = parse(&format!("nt s{I1} qfail {LID_A} {} 1700000000000", enc("直す仕事")));
    assert!(matches!(got, Some(Msg::Note(Note::Shown { kind: NoteKind::QFail, .. }))), "{got:?}");
}

#[test]
fn clidlg_is_built_and_gated_by_its_caps_word() {
    // PC で開いた画面を閉じて送る。srvq と clidlg の両方を言うサーバーへだけ
    assert_eq!(cmd_clidlg_close(LID_A).unwrap(), format!("clidlg {LID_A} close"));
    assert_eq!(cmd_clidlg_close("bad"), Err(CmdError::BadId));
    let line = cmd_clidlg_close(LID_A).unwrap();
    assert!(!caps("conv convsay srvq").allows(&line), "clidlg を言わない受け口へは送らない");
    assert!(!caps("conv convsay clidlg").allows(&line), "srvq が無ければ使わない");
    let neu = caps("conv convsay srvq clidlg");
    assert!(neu.can_clidlg() && neu.allows(&line));
    assert_eq!(CMD_CLIDLG_ON, "clidlg 1");
    assert!(neu.allows(CMD_CLIDLG_ON) && !caps("conv convsay srvq").allows(CMD_CLIDLG_ON), "clidlg を言う受け口にだけ");
    assert!(!neu.allows("clidlg 0") && !neu.allows("clidlg 2") && !neu.allows("clidlg 1 close"), "形の外は送らない");
    assert!(!neu.allows(&format!("clidlg {LID_A} open")) && !neu.allows("clidlg bad close"), "形の外は送らない");
    assert_eq!(parse(&format!("q {LID_A} {I1} wait 1 dialog 0 {}", enc("x"))).map(|m| matches!(m, Msg::SrvQ(it) if it.why == "dialog")), Some(true));
    assert!(matches!(parse(&format!("cli did {LID_A} dlg ok")), Some(Msg::CliDid { what: CliDid::Dlg, .. })));
}
