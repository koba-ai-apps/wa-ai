//! 会話のアーカイブ（`arch`・`archs`・`ar`・`arx`・`proj <n> arch|unarch|unarchp|delall`・`projd` の語 `stale`）の読みと、命令の作り・能力の試験（入出力なし）。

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
    assert_eq!(parse("archs begin 7"), Some(Msg::ArchBegin(7)));
    assert_eq!(parse("archs end 7"), Some(Msg::ArchEnd(7)));
    for bad in ["archs begin", "archs begin x", "archs begin 7 8", "archs mid 7", "archs begin -1", "archs get 3"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn ar_reads_the_project_the_time_the_name_and_an_optional_version() {
    assert_eq!(
        parse(&format!("ar {LID_A} {} 1796871000000 {}", enc("Koto"), enc("会話の名前"))),
        Some(Msg::ArchAr { lid: LID_A.into(), proj: Some("Koto".into()), at: 1_796_871_000_000, title: Some("会話の名前".into()), ver: None })
    );
    // 元のプロジェクトが無い（-）・カードの名前が無い（-）・差の行（版つき）
    assert_eq!(
        parse(&format!("ar {LID_B} - 5 - 9")),
        Some(Msg::ArchAr { lid: LID_B.into(), proj: None, at: 5, title: None, ver: Some(9) })
    );
    // 会話の名前は制御の字を消して 40 字まで（カードの名前はサーバーが切るが、端末でも守る）
    let long = "あ".repeat(60);
    let Some(Msg::ArchAr { title: Some(t), .. }) = parse(&format!("ar {LID_A} - 5 {}", enc(&long))) else { panic!() };
    assert_eq!(t.chars().count(), 40);
    let Some(Msg::ArchAr { title, .. }) = parse(&format!("ar {LID_A} - 5 {}", enc("\n\t "))) else { panic!() };
    assert_eq!(title, None, "掃除して空になる名前は名前なし");
    // 形の外（番号・時刻・名前の字・欄の数）は読み捨てる
    let n = enc("x");
    for bad in [
        "ar".to_owned(),
        format!("ar {LID_A} - 5"),
        format!("ar local_bad - 5 -"),
        format!("ar {LID_A} - x -"),
        format!("ar {LID_A} - -5 -"),
        format!("ar {LID_A} {} 5 -", "A".repeat(401)),
        format!("ar {LID_A} {} 5 -", enc("a\u{200b}b")), // 掃除で変わるプロジェクト名（書式の字）は偽物
        format!("ar {LID_A} {} 5 -", enc(" x")),
        format!("ar {LID_A} - 5 {} 1 2", n),
        format!("ar {LID_A} - 5 {} x", n),
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn arx_reads_the_optional_version() {
    assert_eq!(parse(&format!("arx {LID_A}")), Some(Msg::ArchArx { lid: LID_A.into(), ver: None }));
    assert_eq!(parse(&format!("arx {LID_A} 4")), Some(Msg::ArchArx { lid: LID_A.into(), ver: Some(4) }));
    for bad in ["arx", "arx local_bad", &format!("arx {LID_A} x"), &format!("arx {LID_A} 1 2")] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[test]
fn projd_reads_the_word_stale_too() {
    assert_eq!(parse("projd 3 stale"), Some(Msg::ProjDone { n: 3, word: ProjWord::Stale, id: None }));
    assert_eq!(parse("projd 3 maybe"), None);
}

#[test]
fn commands_are_built_in_the_receivers_shape() {
    assert_eq!(cmd_arch(1, LID_A).unwrap(), format!("proj 1 arch {LID_A}"));
    assert_eq!(cmd_unarch(2, LID_A).unwrap(), format!("proj 2 unarch {LID_A}"));
    assert_eq!(cmd_unarchp(3, Some(" Koto ")).unwrap(), format!("proj 3 unarchp {}", enc("Koto")));
    assert_eq!(cmd_unarchp(4, None).unwrap(), "proj 4 unarchp -", "- ＝元のプロジェクトが無い会話をまとめて未分類へ");
    assert_eq!(cmd_delall(5, "0a1b2c3d", 12).unwrap(), "proj 5 delall 0a1b2c3d 12");
    // 形の外は作らない（送るとサーバーは接続ごと切る）
    assert_eq!(cmd_arch(0, LID_A), Err(CmdError::BadId), "番号は 1 から");
    assert_eq!(cmd_arch(1, "local_bad"), Err(CmdError::BadId));
    assert_eq!(cmd_unarch(1_000_000_000, LID_A), Err(CmdError::BadId), "10 桁");
    assert_eq!(cmd_unarchp(1, Some("   ")), Err(CmdError::BadName));
    assert_eq!(cmd_unarchp(1, Some(&"あ".repeat(41))), Err(CmdError::BadName));
    assert_eq!(cmd_delall(1, "bad id", 1), Err(CmdError::BadId));
    assert_eq!(cmd_delall(1, "0a1b2c3d", 1_000_000_000_000), Err(CmdError::BadId), "版は 12 桁まで");
    assert!(cmd_delall(1, "0a1b2c3d", 999_999_999_999).is_ok());
}

#[test]
fn only_a_receiver_that_says_arch_gets_arch_commands_and_only_in_their_shape() {
    let old = caps("conv convsay proj");
    let new = caps("conv convsay arch");
    let no_conv = caps("arch");
    assert!(new.can_arch() && !old.can_arch() && !no_conv.can_arch(), "会話の板が要る");
    for line in [
        "arch 1".to_owned(),
        "arch 0".to_owned(),
        cmd_arch(1, LID_A).unwrap(),
        cmd_unarch(2, LID_A).unwrap(),
        cmd_unarchp(3, Some("x")).unwrap(),
        cmd_unarchp(4, None).unwrap(),
        cmd_delall(5, "0a1b2c3d", 9).unwrap(),
    ] {
        assert!(new.allows(&line), "{line}");
        assert!(!old.allows(&line), "古い受け口へは送らない: {line}");
    }
    // 形の外は新しいサーバーにも送らない
    for bad in ["arch", "arch 2", "arch 1 1", "proj 1 arch", "proj 1 arch local_bad", "proj 1 unarch -", "proj 1 unarchp", "proj 1 delall x", "proj 1 delall x y", "proj 1 delall x 1 2", "proj 1 delall x 1234567890123", "proj x arch local_a"] {
        assert!(!new.allows(bad), "{bad}");
    }
    // proj だけ・arch だけ（サーバーの設定で別々に切れる）でも、言った物だけが通る
    let both = caps("conv convsay proj arch");
    assert!(both.allows("proj 1 new eA") && both.allows(&cmd_arch(1, LID_A).unwrap()));
    assert!(!new.allows("proj 1 new eA"), "arch だけの受け口へ proj の命令は送らない");
    assert!(!old.allows("arch 1"), "proj だけの受け口へ arch は送らない");
}

#[test]
fn can_has_the_arch_word_and_ignores_the_order() {
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} send,files,sug,proj,arch")) else { panic!() };
    assert!(can.send && can.proj && can.arch && !can.slash);
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} send,proj")) else { panic!() };
    assert!(!can.arch, "来なかった語は偽（古い受け口の札は「アーカイブ」を出さない）");
    let Some(Msg::CliCan { can, .. }) = parse(&format!("can {LID_A} arch,send")) else { panic!() };
    assert!(can.arch && can.send);
}
