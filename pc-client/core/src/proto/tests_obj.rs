//! 物の塊（`co`・`oput`・`odat`・`oend`・`oerr`・`oget`・サーバー）・「/」の一覧の `slash2`・`agyboost`読みと能力の試験（入出力なし）。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const OID: &str = "0123456789ab";

fn enc(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

/// サーバーの普通の PC の能力。
const CAPS_NEW: &str = "conv convsay files agents afiles slash native nsay cxnote usage usage2 clilive cliagy cliauth cliauth2 cliopts clinew2 mwatch side objs slash2 agyboost";

#[test]
fn co_line_reads_every_field_and_the_four_kinds() {
    let line = format!("co 3 17 1700000000123 {OID} i 20480 {}", enc("画像.png"));
    let Some(Msg::Obj(o)) = parse(&line) else { panic!("読めない") };
    assert_eq!((o.epoch, o.seq, o.ms, o.oid.as_str(), o.kind, o.size, o.name.as_str()), (3, 17, 1_700_000_000_123, OID, ObjKind::Image, 20_480, "画像.png"));
    for (c, k) in [("i", ObjKind::Image), ("m", ObjKind::Markdown), ("h", ObjKind::Html), ("p", ObjKind::Pdf), ("f", ObjKind::File)] {
        let Some(Msg::Obj(o)) = parse(&format!("co 1 1 1 {OID} {c} 5 {}", enc("x"))) else { panic!("{c}") };
        assert_eq!(o.kind, k);
        assert_eq!(k.as_char().to_string(), c);
    }
    // 制御の字は空白に・100 字で切る
    let Some(Msg::Obj(o)) = parse(&format!("co 1 1 1 {OID} m 5 {}", enc(&format!("a\nb{}", "あ".repeat(120))))) else { panic!() };
    assert!(!o.name.contains('\n') && o.name.chars().count() == 100, "{}", o.name);
}

#[test]
fn co_line_refuses_a_wrong_shape() {
    let n = enc("x");
    for bad in [
        format!("co 1 1 1 {OID} i 5"),                       // 名前が無い
        format!("co 1 1 1 {OID} z 5 {n}"),                   // 種類
        format!("co 1 1 1 0123456789AB i 5 {n}"),            // 大文字の oid
        format!("co 1 1 1 0123456789a i 5 {n}"),             // 11 桁
        format!("co x 1 1 {OID} i 5 {n}"),                   // 番
        format!("co 1 1 1 {OID} i -5 {n}"),                  // 大きさ
        format!("co 1 1 1 {OID} i 5 {n} extra"),             // 欄が多い
        format!("co 1 1 1 {OID} i 5 ***"),                   // 名前の形
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
}

#[test]
fn oput_odat_oend_oerr_lines() {
    assert_eq!(
        parse(&format!("oput {LID_A} {OID} 9000 i {}", enc("画像.jpg"))),
        Some(Msg::ObjPut { lid: LID_A.into(), oid: OID.into(), size: 9000, kind: ObjKind::Image, name: "画像.jpg".into() })
    );
    assert_eq!(parse(&format!("oput {LID_A} {OID} {} i {}", OBJ_MAX_BYTES + 1, enc("x"))), None, "大きすぎる大きさは受けない");
    let data = vec![0u8, 1, 2, 250, 255];
    assert_eq!(parse(&format!("odat {OID} 4500 {}", URL_SAFE_NO_PAD.encode(&data))), Some(Msg::ObjData { oid: OID.into(), off: 4500, data }));
    assert_eq!(parse(&format!("odat {OID} 0 .")), Some(Msg::ObjData { oid: OID.into(), off: 0, data: vec![] }));
    assert_eq!(parse(&format!("odat {OID} 0 ***")), None);
    let sha = sha256_hex(b"abc");
    assert_eq!(sha, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(parse(&format!("oend {OID} {sha}")), Some(Msg::ObjEnd { oid: OID.into(), sha }));
    assert_eq!(parse(&format!("oend {OID} abc")), None, "sha256 は 64 桁");
    assert_eq!(parse(&format!("oerr {LID_A} {OID} gone")), Some(Msg::ObjErr { lid: LID_A.into(), oid: OID.into(), word: "gone".into() }));
    assert_eq!(parse(&format!("oerr {LID_A} {OID} GONE")), None);
    assert_eq!(parse(&format!("oerr {LID_A} {OID}")), None);
}

#[test]
fn oget_line_and_the_gates() {
    assert_eq!(cmd_oget(LID_A, OID).unwrap(), format!("oget {LID_A} {OID}"));
    assert_eq!(cmd_oget("x", OID), Err(CmdError::BadId));
    assert_eq!(cmd_oget(LID_A, "XYZ"), Err(CmdError::BadId));
    let c = caps(CAPS_NEW);
    assert!(c.can_objs() && c.allows(&cmd_oget(LID_A, OID).unwrap()) && c.allows("sessions 11"));
    assert_eq!(c.sessions_level(), 11, "objs を言う受け口へは sessions 11");
    // 古いサーバー（objs なし）は今まで通り 10・oget は送らない（サーバーは知らない命令で接続ごと切る）
    let old = caps("conv convsay files agents afiles slash native nsay cxnote usage usage2 clilive cliagy cliauth cliauth2");
    assert_eq!(old.sessions_level(), 10);
    assert!(!old.can_objs() && !old.allows(&cmd_oget(LID_A, OID).unwrap()) && !old.allows("sessions 11"));
    // objs だけでは足りない（CLI の会話の段が要る）
    assert!(!caps("conv convsay objs").can_objs());
}

#[test]
fn slash2_and_agyboost_are_caps_words_that_old_receivers_do_not_say() {
    let c = caps(CAPS_NEW);
    assert!(c.can_slash() && c.can_slash2() && c.can_agy_boost());
    let old = caps("conv convsay slash clilive cliagy clinew2 cliopts");
    assert!(old.can_slash() && !old.can_slash2() && !old.can_agy_boost());
    assert!(!caps("conv convsay slash2").can_slash2(), "slash を言わなければ slash2 だけでは足りない");
    assert!(!caps("conv convsay clilive clinew2 agyboost").can_agy_boost(), "Antigravity の CLI（cliagy）が要る");
}

#[test]
fn slash3_is_a_caps_word_for_codex_app_conversations() {
    assert!(caps("conv convsay slash slash3").can_slash3());
    assert!(!caps(CAPS_NEW).can_slash3(), "受け口 1.86.8 より前は言わない");
    assert!(!caps("conv convsay slash3").can_slash3(), "slash を言わなければ slash3 だけでは足りない");
}

#[test]
fn objfile_cap_gates_the_declaration_and_kind_f_oput_parses() {
    let old = caps(CAPS_NEW);
    assert!(!old.can_objfile() && !old.allows(CMD_OBJFILE_ON) && !old.allows(CMD_OBJFILE_OFF));
    let with_f = caps(&format!("{CAPS_NEW} objfile"));
    assert!(with_f.can_objfile() && with_f.allows(CMD_OBJFILE_ON) && with_f.allows(CMD_OBJFILE_OFF));
    assert!(!with_f.allows("objfile 2"));
    assert!(!caps("conv convsay objfile").can_objfile(), "objs が無ければ objfile だけでは足りない");
    assert_eq!(
        parse(&format!("oput {LID_A} {OID} 1234 f {}", enc("sample-1.0.17.apk"))),
        Some(Msg::ObjPut { lid: LID_A.into(), oid: OID.into(), size: 1234, kind: ObjKind::File, name: "sample-1.0.17.apk".into() })
    );
}

#[test]
fn preview_cap_gates_the_declaration_and_kind_w_parses() {
    let old = caps(CAPS_NEW);
    assert!(!old.can_preview() && !old.allows(CMD_PREVIEW_ON) && !old.allows(CMD_PREVIEW_OFF));
    let with_w = caps(&format!("{CAPS_NEW} preview"));
    assert!(with_w.can_preview() && with_w.allows(CMD_PREVIEW_ON) && with_w.allows(CMD_PREVIEW_OFF));
    assert!(!with_w.allows("preview 2") && !with_w.allows("preview") && !with_w.allows("preview 1 x"));
    assert!(!caps("conv convsay preview").can_preview(), "objs が無ければ preview だけでは足りない");
    assert_eq!((ObjKind::from_char("w"), ObjKind::Preview.as_char()), (Some(ObjKind::Preview), 'w'));
    assert_eq!(
        parse(&format!("oput {LID_A} {OID} 1234 w {}", enc("見本"))),
        Some(Msg::ObjPut { lid: LID_A.into(), oid: OID.into(), size: 1234, kind: ObjKind::Preview, name: "見本".into() })
    );
}

#[test]
fn a_preview_co_line_says_artifact_with_a_last_field_and_unknown_fields_are_ignored() {
    let co = |tail: &str, kind: &str, name: &str| parse(&format!("co 3 17 5 {OID} {kind} 100 {}{tail}", enc(name)));
    let read = |m: Option<Msg>| match m {
        Some(Msg::Obj(o)) => Some((o.name, o.artifact)),
        _ => None,
    };
    assert_eq!(read(co("", "w", "見本")), Some(("見本".to_owned(), false)), "無ければ HTML");
    assert_eq!(read(co(" a", "w", "見本")), Some(("見本".to_owned(), true)));
    assert_eq!(read(co(" zz", "w", "見本")), Some(("見本".to_owned(), false)), "知らない欄は読み捨てる");
    assert_eq!(read(co(" a zz", "w", "見本")), Some(("見本".to_owned(), true)));
    assert_eq!(read(co("", "w", "見本\ta")), Some(("見本".to_owned(), true)), "題の欄にタブで足した形");
    assert_eq!(read(co("", "w", "見本\tzz")), Some(("見本".to_owned(), false)));
    for kind in ["i", "m", "h", "p", "f"] {
        assert_eq!(co(" a", kind, "x"), None, "ほかの種類の形は変えない: {kind}");
        assert_eq!(read(co("", kind, "x\ta")), Some(("x a".to_owned(), false)));
    }
}
