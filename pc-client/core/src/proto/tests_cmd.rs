//! 送る命令の作り・「打つ・押す・始める」側の受ける行・能力の宣言の試験（入出力なし）。
//! 本物のサーバーとの突き合わせは `tests/integration.rs`。

use super::*;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const LID_B: &str = "local_0000000b-0000-4000-8000-00000000000b";

fn b64(s: &str) -> String {
    if s.is_empty() { ".".to_string() } else { URL_SAFE_NO_PAD.encode(s.as_bytes()) }
}

fn caps(words: &str) -> Caps {
    Caps(words.split_whitespace().map(str::to_string).collect())
}

// ---------------------------------------------------------------- 送る

#[test]
fn csay_shapes_and_limits() {
    assert_eq!(cmd_csay(LID_A, "続けて", false).unwrap(), format!("csay {LID_A} {}", b64("続けて")));
    assert_eq!(cmd_csay(LID_A, "続けて", true).unwrap(), format!("csay {LID_A} {} b", b64("続けて")));
    assert_eq!(cmd_csay(LID_A, "", false).unwrap(), format!("csay {LID_A} ."), "空＝灰色の候補");
    assert_eq!(cmd_csay(LID_A, "", true).unwrap(), format!("csay {LID_A} . b"));
    // 改行は通る・行の中に空白の区切りを増やさない（base64url に空白は無い）
    let l = cmd_csay(LID_A, "1行目\n2行目 空白あり", false).unwrap();
    assert_eq!(l.split(' ').count(), 3, "{l}");
    // 字数は UTF-16: 1000 ちょうどは通り 1001 は断る・絵文字（2 つ）は 500 個まで
    assert!(cmd_csay(LID_A, &"あ".repeat(1000), false).is_ok());
    assert_eq!(cmd_csay(LID_A, &"あ".repeat(1001), false), Err(CmdError::TooLong));
    assert!(cmd_csay(LID_A, &"😀".repeat(500), false).is_ok());
    assert_eq!(cmd_csay(LID_A, &"😀".repeat(501), false), Err(CmdError::TooLong));
    // 制御の字・DEL・タブは断る（clean_text を通してから）
    for bad in ["a\u{0}b", "a\tb", "a\rb", "a\u{7f}"] {
        assert_eq!(cmd_csay(LID_A, bad, false), Err(CmdError::Control), "{bad:?}");
    }
    assert_eq!(cmd_csay("local_zz", "x", false), Err(CmdError::BadId));
    assert_eq!(cmd_csay(&LID_A.to_uppercase(), "x", false), Err(CmdError::BadId));
}

#[test]
fn clean_text_and_say_unsafe() {
    assert_eq!(clean_text("a\r\nb\rc\td  \n\n"), "a\nb\nc d");
    assert_eq!(clean_text("\n\n  x  \n\n\n"), "  x");
    assert_eq!(clean_text("a\u{0}b\u{b}c\u{7f}"), "abc");
    assert!(cmd_csay(LID_A, &clean_text("貼った\u{b}字\r\n次"), false).is_ok());
    for t in ["", "  ", "@a", "/model", "!ls", "＠x", "／x", "！x", "  /x"] {
        assert!(say_unsafe(t), "{t:?}");
    }
    for t in ["はい", "a/b", "1 /x"] {
        assert!(!say_unsafe(t), "{t:?}");
    }
}

#[test]
fn say_hint_choose() {
    assert_eq!(cmd_say(12, None, "はい", false).unwrap(), format!("say 12 - {}", b64("はい")));
    assert_eq!(cmd_say(12, Some(2), "はい", true).unwrap(), format!("say 12 2 {} b", b64("はい")));
    assert_eq!(cmd_say(12, Some(10), "x", false), Err(CmdError::BadButton));
    assert_eq!(cmd_say(12, None, "", false), Err(CmdError::Empty), "空の送るは hint");
    assert_eq!(cmd_say(1_000_000_000_000_000_000, None, "x", false), Err(CmdError::BadId), "19 桁");
    assert_eq!(cmd_hint(None, false).unwrap(), "hint -");
    assert_eq!(cmd_hint(None, true).unwrap(), "hint -", "- には b を付けない");
    assert_eq!(cmd_hint(Some(7), false).unwrap(), "hint 7");
    assert_eq!(cmd_hint(Some(7), true).unwrap(), "hint 7 b");
    assert_eq!(cmd_choose(34, 0).unwrap(), "choose 34 0");
    assert_eq!(cmd_choose(34, 3).unwrap(), "choose 34 3");
    assert_eq!(cmd_choose(34, 10), Err(CmdError::BadButton));
}

#[test]
fn fb_is_cleaned_like_the_server() {
    assert_eq!(cmd_fb("直して\r\nください").unwrap(), format!("fb {}", b64("直して ください")));
    assert_eq!(cmd_fb("  a\nb\u{200b}c  ").unwrap(), format!("fb {}", b64("a b c")), "制御・書式の字は空白に");
    assert_eq!(cmd_fb("👨\u{200d}👩").unwrap(), format!("fb {}", b64("👨\u{200d}👩")), "ZWJ は残す");
    assert_eq!(cmd_fb(" \n\t "), Err(CmdError::Empty), "空白だけ＝書かない");
    assert!(cmd_fb(&"あ".repeat(300)).is_ok());
    assert_eq!(cmd_fb(&"あ".repeat(301)), Err(CmdError::TooLong));
    // 絵文字は 1 字（Python の字数）と数える＝UTF-16 では 2 だが 300 個まで通る
    assert!(cmd_fb(&"😀".repeat(300)).is_ok());
}

#[test]
fn cli_commands() {
    assert_eq!(cmd_cli_dirs(), "cli dirs");
    let line = cmd_cli_new("ccli", "C:/work/作業", "はじめまして").unwrap();
    assert_eq!(line, format!("cli new ccli {} {}", b64("C:/work/作業"), b64("はじめまして")));
    assert_eq!(cmd_cli_new("bogus", "C:/w", "x"), Err(CmdError::BadKind));
    assert_eq!(cmd_cli_new("claude", "C:/w", "x"), Err(CmdError::BadKind), "cli の種類は ccli・xcli・gcli");
    assert_eq!(cmd_cli_new("ccli", "", "x"), Err(CmdError::Empty));
    assert_eq!(cmd_cli_new("ccli", "C:/w", ""), Err(CmdError::Empty), "最初の文が要る");
    assert_eq!(cmd_cli_new("ccli", &"a".repeat(401), "x"), Err(CmdError::TooLong));
    assert!(cmd_cli_new("ccli", &"a".repeat(400), "x").is_ok());
    assert_eq!(cmd_cli_new("ccli", "C:/w\n", "x"), Err(CmdError::Control));
    assert_eq!(cmd_cli_new("xcli", "C:/w", &"あ".repeat(1001)), Err(CmdError::TooLong));

    // new2
    let l = cmd_cli_new2("ccli", "C:/w", Some("opus"), Some("high"), "plan", "文").unwrap();
    assert_eq!(l, format!("cli new2 ccli {} opus high plan {}", b64("C:/w"), b64("文")));
    let l = cmd_cli_new2("xcli", "C:/w", None, None, "ask", "文").unwrap();
    assert_eq!(l, format!("cli new2 xcli {} - - ask {}", b64("C:/w"), b64("文")));
    assert_eq!(l.split(' ').count(), 8, "cli new2 と6つの欄");
    assert_eq!(cmd_cli_new2("ccli", "C:/w", Some("Opus"), None, "ask", "x"), Err(CmdError::BadValue), "大文字は表の外の形");
    assert_eq!(cmd_cli_new2("ccli", "C:/w", Some("-x"), None, "ask", "x"), Err(CmdError::BadValue), "頭が - は旗に読まれる");
    assert_eq!(cmd_cli_new2("ccli", "C:/w", Some(&"a".repeat(49)), None, "ask", "x"), Err(CmdError::BadValue));
    assert!(cmd_cli_new2("ccli", "C:/w", Some(&"a".repeat(48)), None, "ask", "x").is_ok());
    assert!(cmd_cli_new2("ccli", "C:/w", Some("gpt-5.5[1m]"), Some("x-high"), "ask", "x").is_ok());
    assert_eq!(cmd_cli_new2("ccli", "C:/w", None, Some("a b"), "ask", "x"), Err(CmdError::BadValue));
    assert_eq!(cmd_cli_new2("ccli", "C:/w", None, None, "auto", "文").unwrap(), format!("cli new2 ccli {} - - auto {}", b64("C:/w"), b64("文")), "自動（受け口 1.85）");
    assert_eq!(cmd_cli_new2("ccli", "C:/w", None, None, "acceptEdits", "x"), Err(CmdError::BadPerm), "編集を許す型は出さない");
    assert_eq!(cmd_cli_new2("gcli", "C:/w", None, None, "edits", "x"), Err(CmdError::BadPerm), "Antigravity も表に無い型は言わない");
    assert_eq!(cmd_cli_new2("ccli", "C:/w", None, None, "bypassPermissions", "x"), Err(CmdError::BadPerm));
    assert_eq!(cmd_cli_new2("gcli", "C:/w", Some("gemini-3"), None, "plan", "文").unwrap(), format!("cli new2 gcli {} gemini-3 - plan {}", b64("C:/w"), b64("文")));

    assert_eq!(cmd_cli_opts("ccli").unwrap(), "cli opts ccli");
    assert_eq!(cmd_cli_opts("claude"), Err(CmdError::BadKind));
    assert_eq!(cmd_cli_perm(LID_A, "p12", true).unwrap(), format!("cli perm {LID_A} p12 y"));
    assert_eq!(cmd_cli_perm(LID_A, "p12", false).unwrap(), format!("cli perm {LID_A} p12 n"));
    for rid in ["12", "p", "px", "P1", "p1234567890", "-"] {
        assert_eq!(cmd_cli_perm(LID_A, rid, true), Err(CmdError::BadId), "{rid}");
    }
    // 種類で答える・断る一言（1 行・制御の字を除く・上限で切る）
    assert_eq!(cmd_cli_perm_kind(LID_A, "p897116693", "allow_session", None).unwrap(), format!("cli perm {LID_A} p897116693 allow_session"));
    assert_eq!(cmd_cli_perm_kind(LID_A, "p1", "reject_once", Some(" 別の\n名前で\u{7}")).unwrap(), format!("cli perm {LID_A} p1 reject_once {}", b64("別の 名前で")));
    assert_eq!(cmd_cli_perm_kind(LID_A, "p1", "reject_once", Some("  ")).unwrap(), format!("cli perm {LID_A} p1 reject_once"), "空の一言は付けない");
    let long = "あ".repeat(PERM_NOTE_MAX + 5);
    assert_eq!(cmd_cli_perm_kind(LID_A, "p1", "reject_once", Some(&long)).unwrap(), format!("cli perm {LID_A} p1 reject_once {}", b64(&"あ".repeat(PERM_NOTE_MAX))));
    assert_eq!(cmd_cli_perm_kind(LID_A, "p1", "allow_once", Some("x")), Err(CmdError::BadKind), "一言は断る時だけ");
    assert_eq!(cmd_cli_perm_kind(LID_A, "p1", "note", None), Err(CmdError::BadKind));
    assert_eq!(cmd_cli_perm_kind(LID_A, "q1", "allow_once", None), Err(CmdError::BadId));
    assert_eq!(cmd_cli_stop(LID_B).unwrap(), format!("cli stop {LID_B}"));
    assert_eq!(cmd_cli_stop("x"), Err(CmdError::BadId));
}

#[test]
fn agents_and_anew() {
    assert_eq!(cmd_agents(), "agents");
    assert_eq!(cmd_anew("gemini", "はじめまして").unwrap(), format!("anew gemini {}", b64("はじめまして")));
    assert_eq!(cmd_anew("ccli", "x"), Err(CmdError::BadKind));
    assert_eq!(cmd_anew("claude", ""), Err(CmdError::Empty));
    assert!(cmd_anew("codex", &"あ".repeat(1000)).is_ok());
    assert_eq!(cmd_anew("local", &"あ".repeat(1001)), Err(CmdError::TooLong));
}

#[test]
fn file_commands_match_phone() {
    assert_eq!(cmd_fput(1, 3, "写真.png").unwrap(), format!("fput 1 3 {}", b64("写真.png")));
    assert_eq!(cmd_fput(0, 3, "a"), Err(CmdError::BadId));
    assert_eq!(cmd_fput(1, 0, "a"), Err(CmdError::BadSize));
    assert!(cmd_fput(1, FILE_MAX, "a").is_ok());
    assert_eq!(cmd_fput(1, FILE_MAX + 1, "a"), Err(CmdError::BadSize));
    assert_eq!(clean_file_name(" a\u{1}b.txt "), "a_b.txt");
    assert_eq!(clean_file_name(""), "file");
    let long = format!("{}.jpeg", "あ".repeat(200));
    let c = clean_file_name(&long);
    assert_eq!(c.chars().count(), FILE_NAME_MAX);
    assert!(c.ends_with(".jpeg"), "拡張子を残す");
    // 4500 バイトずつ・終わりの端数・越えれば None
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
    let l0 = cmd_fdat(5, &data, 0).unwrap();
    assert_eq!(l0.split(' ').take(3).collect::<Vec<_>>(), ["fdat", "5", "0"]);
    let body = l0.split(' ').nth(3).unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(body).unwrap(), &data[..FILE_CHUNK]);
    assert!(body.len() <= 6000, "受け口の FILE_CHUNK");
    let last = cmd_fdat(5, &data, 9000).unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(last.split(' ').nth(3).unwrap()).unwrap(), &data[9000..]);
    assert!(cmd_fdat(5, &data, 10_000).is_none());
    assert_eq!(cmd_fend(5, b"abc"), "fend 5 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

// ---------------------------------------------------------------- 受ける

fn msg(body: &str) -> Option<Msg> {
    parse(body)
}

#[test]
fn csaid_said_hinted_answer() {
    assert_eq!(msg(&format!("csaid {LID_A} ok .")), Some(Msg::Csaid { lid: LID_A.into(), word: "ok".into(), head: None }));
    assert_eq!(
        msg(&format!("csaid {LID_A} ok {}", b64("はい、数えて"))),
        Some(Msg::Csaid { lid: LID_A.into(), word: "ok".into(), head: Some("はい、数えて".into()) })
    );
    // 頭は ok の時だけ・長い・制御の字は捨てる（訳は残す）
    let Some(Msg::Csaid { head, .. }) = msg(&format!("csaid {LID_A} noq {}", b64("x"))) else { panic!() };
    assert_eq!(head, None);
    let Some(Msg::Csaid { head, .. }) = msg(&format!("csaid {LID_A} ok {}", b64(&"あ".repeat(21)))) else { panic!() };
    assert_eq!(head, None, "20 字まで");
    let Some(Msg::Csaid { head, .. }) = msg(&format!("csaid {LID_A} ok {}", b64(&format!("{}…", "あ".repeat(20))))) else { panic!() };
    assert!(head.is_some(), "20 字＋省略の印");
    let Some(Msg::Csaid { head, .. }) = msg(&format!("csaid {LID_A} ok {}", b64("a\u{202e}b"))) else { panic!() };
    assert_eq!(head, None, "向きを変える字");
    // サーバー（CLI の会話へ送る）の語も読める
    for w in ["running", "busy", "gone", "ro", "unsafe", "noadd", "stop", "nohint", "noq", "error", "maybe", "deelev", "fail", "none", "slow"] {
        assert!(matches!(msg(&format!("csaid {LID_A} {w} .")), Some(Msg::Csaid { .. })), "{w}");
    }
    assert_eq!(msg("csaid local_zz ok ."), None);
    assert_eq!(msg(&format!("csaid {LID_A} OK .")), None);
    assert_eq!(msg(&format!("csaid {LID_A} ok")), None);

    assert_eq!(msg("said 12 ok"), Some(Msg::Said { id: 12, word: "ok".into() }));
    assert_eq!(msg("said x ok"), None);
    assert_eq!(msg("hinted nohint"), Some(Msg::Hinted("nohint".into())));
    assert_eq!(msg("hinted"), None);
    assert_eq!(msg("answer 34 2 ok"), Some(Msg::Answer { id: 34, n: 2, word: "ok".into() }));
    assert_eq!(msg("answer 34 22 ok"), None);
}

#[test]
fn choices_reply_replies_rmeta() {
    assert_eq!(
        msg(&format!("choices 5 none")),
        Some(Msg::Choices(Choice { id: 5, kind: None, at: 0, title: String::new(), question: String::new(), options: vec![] }))
    );
    let Some(Msg::Choices(c)) = msg(&format!("choices 5 wrap_up 1700000000000 {} {} {} {}", b64("会話"), b64("どうする？"), b64("はい"), b64("いいえ"))) else {
        panic!()
    };
    assert_eq!((c.id, c.kind.as_deref(), c.at, c.question.as_str(), c.options.len()), (5, Some("wrap_up"), 1_700_000_000_000, "どうする？", 2));
    assert!(!c.none());
    assert_eq!(msg("choices 5 wrap_up 1 . . ."), None, "釦の言葉が空");
    let opts5 = vec![b64("a"); 5].join(" ");
    assert_eq!(msg(&format!("choices 5 ask 1 . . {opts5}")), None, "釦は 4 つまで");

    let l = format!("reply 9 ask 1700000000000 b {} {} {} {} {} {}", b64("会話 ❓"), b64("要約"), b64("どれ？"), b64("本文\n2行"), b64("案1"), b64("案2"));
    let Some(Msg::Reply(r)) = msg(&l) else { panic!("{l}") };
    assert_eq!((r.id, r.kind, r.mark, r.options.len()), (9, ReplyKind::Ask, 'b', 2));
    assert_eq!((r.title.as_str(), r.body.as_str()), ("会話 ❓", "本文\n2行"));
    assert!(r.needs_answer());
    let Some(Msg::Reply(r)) = msg(&format!("reply 10 reply 1 - . . . {}", b64("読むだけ"))) else { panic!() };
    assert_eq!((r.kind, r.mark, r.options.len(), r.needs_answer()), (ReplyKind::Reply, '-', 0, false));
    assert_eq!(msg(&format!("reply 10 reply 1 g . . . . {}", b64("釦"))), None, "読むだけの札に釦");
    assert_eq!(msg("reply 10 bogus 1 g . . . ."), None);
    assert_eq!(msg("reply 10 ask 1 G . . . ."), None, "色の印は小文字か -");

    assert_eq!(msg("replies 9 8 7"), Some(Msg::Replies(vec![9, 8, 7])));
    assert_eq!(msg("replies -"), Some(Msg::Replies(vec![])));
    assert_eq!(msg("replies 1 2 3 4 5 6 7 8 9"), None, "8 つまで");
    assert_eq!(msg("replies x"), None);

    assert_eq!(
        msg(&format!("rmeta 9 {LID_A} {} .", b64("注釈"))),
        Some(Msg::ReplyMeta { id: 9, conv: ReplyConv::Lid(LID_A.into()), notes: vec!["注釈".into(), String::new()] })
    );
    assert_eq!(msg("rmeta 9 -"), Some(Msg::ReplyMeta { id: 9, conv: ReplyConv::Missing, notes: vec![] }));
    assert_eq!(msg("rmeta 9 ?"), Some(Msg::ReplyMeta { id: 9, conv: ReplyConv::Unknown, notes: vec![] }));
    assert_eq!(msg("rmeta 9 local_zz"), None);

    // 自分の言葉も受けるカードの印（rmeta・reply の前に来る）
    assert_eq!(msg("rother 900000000000000008"), Some(Msg::ReplyOther { id: 900_000_000_000_000_008 }));
    assert_eq!(msg("rother 9 10"), None);
    assert_eq!(msg("rother x"), None);
    assert_eq!(msg("rother"), None);
}

#[test]
fn agents_anewed_fsaved() {
    assert_eq!(
        msg("agents claude,1 gemini,1 codex,0 local,0"),
        Some(Msg::Agents(vec![
            ("claude".into(), AgentState::Ready),
            ("gemini".into(), AgentState::Ready),
            ("codex".into(), AgentState::Missing),
            ("local".into(), AgentState::Missing)
        ]))
    );
    let Some(Msg::Agents(a)) = msg("agents claude,2 codex,3 gcli,1") else { panic!() };
    assert_eq!(a[0].1, AgentState::NoLogin);
    assert_eq!(a[1].1, AgentState::Expired);
    assert!(a[1].1.usable() && !AgentState::Missing.usable());
    assert_eq!(msg("agents -"), Some(Msg::Agents(vec![])));
    assert_eq!(msg("agents claude,9"), None);
    assert_eq!(msg("agents bogus,1"), None);
    assert_eq!(msg("agents claude,1 claude,1"), None);

    assert_eq!(msg(&format!("anewed gemini {LID_A} ok")), Some(Msg::Anewed { kind: "gemini".into(), lid: Some(LID_A.into()), word: "ok".into() }));
    assert_eq!(msg("anewed codex - none"), Some(Msg::Anewed { kind: "codex".into(), lid: None, word: "none".into() }));
    assert_eq!(msg("anewed codex - ok"), None, "ok なのに番号が無い");
    assert_eq!(msg(&format!("anewed codex {LID_A} busy")), None, "ok でないのに番号がある");
    assert_eq!(msg("anewed ccli - none"), None, "anew の種類ではない");

    assert_eq!(
        msg(&format!("fsaved 3 ok {}", b64("C:/Users/x/inbox/写真.png"))),
        Some(Msg::Fsaved { id: 3, word: "ok".into(), path: Some("C:/Users/x/inbox/写真.png".into()) })
    );
    assert_eq!(msg("fsaved 3 big ."), Some(Msg::Fsaved { id: 3, word: "big".into(), path: None }));
    assert_eq!(msg("fsaved 3 ok ."), None);
    assert_eq!(msg(&format!("fsaved 3 big {}", b64("C:/x"))), None);
    assert_eq!(msg(&format!("fsaved 3 ok {}", b64("a\nb"))), None, "制御の字");
    assert_eq!(msg("fsaved 1234567890 big ."), None);
}

#[test]
fn cli_lines() {
    // cli dirs
    let l = format!("cli dirs ccli,xcli {},{} {},{}", b64("作業"), b64("C:/work"), b64("b"), b64("C:/b"));
    let Some(Msg::CliDirs(d)) = msg(&l) else { panic!("{l}") };
    assert_eq!(d.kinds, vec![CliKind { kind: "ccli".into(), auth: CliAuth::Ready }, CliKind { kind: "xcli".into(), auth: CliAuth::Ready }]);
    assert_eq!(d.dirs, vec![DirCand { name: "作業".into(), path: "C:/work".into() }, DirCand { name: "b".into(), path: "C:/b".into() }]);
    assert!(d.has("ccli") && !d.has("gcli"));
    let Some(Msg::CliDirs(d)) = msg(&format!("cli dirs ccli!,xcli~,gcli {},{}", b64("a"), b64("C:/a"))) else { panic!() };
    assert_eq!(d.kinds.iter().map(|k| k.auth).collect::<Vec<_>>(), [CliAuth::NoLogin, CliAuth::Expired, CliAuth::Ready]);
    assert_eq!(msg("cli dirs - -"), Some(Msg::CliDirs(CliDirs::default())), "CLI が無い受け口");
    assert_eq!(msg("cli dirs ccli -"), Some(Msg::CliDirs(CliDirs { kinds: vec![CliKind { kind: "ccli".into(), auth: CliAuth::Ready }], dirs: vec![] })));
    assert_eq!(msg("cli dirs bogus -"), None);
    assert_eq!(msg("cli dirs ccli,ccli -"), None);
    assert_eq!(msg("cli dirs ccli"), None);
    assert_eq!(msg(&format!("cli dirs ccli {}", b64("x"))), None, "道が無い候補");
    assert_eq!(msg("cli dirs ccli .,."), None, "空の名前");
    let dir = format!("{},{}", b64("n"), b64("C:/p"));
    assert!(msg(&format!("cli dirs ccli {}", vec![dir.as_str(); 16].join(" "))).is_some());
    assert_eq!(msg(&format!("cli dirs ccli {}", vec![dir.as_str(); 17].join(" "))), None, "候補は 16 まで");

    // cli newed（badopt は以前の新しい語）
    assert_eq!(msg(&format!("cli newed ccli {LID_A} ok")), Some(Msg::CliNewed { kind: "ccli".into(), lid: Some(LID_A.into()), word: "ok".into() }));
    for w in ["nodir", "stop", "none", "busy", "unsafe", "error", "badopt"] {
        assert_eq!(msg(&format!("cli newed xcli - {w}")), Some(Msg::CliNewed { kind: "xcli".into(), lid: None, word: w.into() }), "{w}");
    }
    assert_eq!(msg("cli newed ccli - ok"), None);
    assert_eq!(msg(&format!("cli newed ccli {LID_A} stop")), None);
    assert_eq!(msg("cli newed claude - none"), None);

    // cli did
    assert_eq!(msg(&format!("cli did {LID_A} perm ok")), Some(Msg::CliDid { lid: LID_A.into(), what: CliDid::Perm, word: "ok".into() }));
    assert_eq!(msg(&format!("cli did {LID_A} stop idle")), Some(Msg::CliDid { lid: LID_A.into(), what: CliDid::Stop, word: "idle".into() }));
    assert_eq!(msg(&format!("cli did {LID_A} kill ok")), None);

    // cli perm（問いの番と中身）・無い時
    let Some(Msg::CliPerm { lid, rid, text }) = msg(&format!("cli perm {LID_A} p3 {}", b64("Bash\techo hi > x.txt"))) else { panic!() };
    assert_eq!((lid.as_str(), rid.as_deref(), perm_parts(&text)), (LID_A, Some("p3"), ("Bash", "echo hi > x.txt")));
    assert_eq!(msg(&format!("cli perm {LID_A} - .")), Some(Msg::CliPerm { lid: LID_A.into(), rid: None, text: String::new() }));
    assert_eq!(msg(&format!("cli perm {LID_A} - {}", b64("x"))), None, "番が無いのに字がある");
    assert_eq!(msg(&format!("cli perm {LID_A} p3 .")), None, "番があるのに字が無い");
    assert_eq!(msg(&format!("cli perm {LID_A} q3 {}", b64("x"))), None);
    assert_eq!(perm_parts("道具"), ("道具", ""));
    // cli permk（サーバー）: 知っている種類だけ（決まった並び）
    assert_eq!(
        msg(&format!("cli permk {LID_A} p3 reject_once,note,allow_session,allow_once,allow_sometimes")),
        Some(Msg::CliPermKinds { lid: LID_A.into(), rid: "p3".into(), kinds: vec!["allow_once".into(), "allow_session".into(), "reject_once".into(), "note".into()] })
    );
    assert_eq!(msg(&format!("cli permk {LID_A} q3 allow_once")), None);
    assert_eq!(msg(&format!("cli permk {LID_A} p3")), None);

    // cli draft
    assert_eq!(msg(&format!("cli draft {LID_A} {}", b64("考えて"))), Some(Msg::CliDraft { lid: LID_A.into(), text: "考えて".into() }));
    assert_eq!(msg(&format!("cli draft {LID_A} .")), Some(Msg::CliDraft { lid: LID_A.into(), text: String::new() }));
    assert_eq!(msg("cli draft local_zz ."), None);
    assert_eq!(msg("cli bogus x"), None);
    assert_eq!(msg("cli"), None);
}

fn opts_line(kind: &str, json: &str) -> String {
    format!("cli opts {kind} {}", URL_SAFE_NO_PAD.encode(json))
}

#[test]
fn cli_opts_table() {
    let json = r#"{"models":[{"id":"opus","name":"Opus 5.5","efforts":["low","medium","high"],"def_effort":"medium"},
        {"id":"sonnet","name":"","efforts":[],"def_effort":null}],"def_model":"opus","perms":["ask","plan"],"account":"secret@example.com"}"#;
    let Some(Msg::CliOpts(o)) = msg(&opts_line("ccli", json)) else { panic!() };
    assert_eq!(o.kind, "ccli");
    assert_eq!(o.models.len(), 2);
    assert_eq!((o.models[0].id.as_str(), o.models[0].name.as_str(), o.models[0].def_effort.as_deref()), ("opus", "Opus 5.5", Some("medium")));
    assert_eq!(o.models[1].name, "sonnet", "名前が空なら id");
    assert_eq!(o.def_model.as_deref(), Some("opus"));
    assert_eq!(o.perms, ["ask", "plan"]);
    // allows＝サーバーの opts_ok と同じ（画面の「始める」の目安）
    assert!(o.allows(None, None, "ask") && o.allows(Some("opus"), Some("high"), "plan"));
    assert!(!o.allows(Some("opus"), Some("max"), "ask"), "強さが表の外");
    assert!(!o.allows(Some("haiku"), None, "ask"), "モデルが表の外");
    assert!(!o.allows(Some("sonnet"), Some("high"), "ask"), "sonnet に強さは無い");
    assert!(!o.allows(None, None, "auto"), "権限が表の外");
    assert!(o.allows(None, Some("low"), "ask"), "model なしは既定のモデルの強さ");
    assert_eq!(o.efforts_for(None), ["low", "medium", "high"]);
    assert!(o.efforts_for(Some("nothere")).is_empty());

    // 表がまだ空の間は model・effort が無い時だけ通る
    let Some(Msg::CliOpts(e)) = msg(&opts_line("xcli", r#"{"models":[],"def_model":null,"perms":["ask"]}"#)) else { panic!() };
    assert!(e.models.is_empty());
    assert!(e.allows(None, None, "ask") && !e.allows(Some("opus"), None, "ask") && !e.allows(None, Some("low"), "ask") && !e.allows(None, None, "plan"));

    // 形の合わない物は捨てる（行ごと捨てない）・重なり・上限・既定の照らし直し
    let Some(Msg::CliOpts(o)) = msg(&opts_line(
        "ccli",
        r#"{"models":[{"id":"Opus"},{"id":"-x"},{"id":"a","efforts":["low","Low","low","x y"],"def_effort":"zzz"},{"id":"a"},7,{"id":"b"}],
            "def_model":"nothere","perms":["ask","auto","ask","bypassPermissions"]}"#,
    )) else {
        panic!()
    };
    assert_eq!(o.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(o.models[0].efforts, ["low"]);
    assert_eq!(o.models[0].def_effort, None);
    assert_eq!(o.def_model, None);
    assert_eq!(o.perms, ["ask", "auto"], "auto（受け口 1.85）は入る・編集を許す型（bypassPermissions）は表に入れない");
    // Antigravity（gcli）の表も同じ形（サーバー・perms は ask・plan）
    let json = r#"{"models":[{"id":"gemini-3","efforts":["low","high"]}],"def_model":"gemini-3","perms":["ask","plan"]}"#;
    let Some(Msg::CliOpts(o)) = msg(&opts_line("gcli", json)) else { panic!() };
    assert_eq!((o.kind.as_str(), o.perms.clone()), ("gcli", vec!["ask".to_owned(), "plan".to_owned()]));
    assert!(o.allows(Some("gemini-3"), Some("high"), "plan") && !o.allows(Some("gemini-3"), None, "auto"));
    let many: Vec<String> = (0..20).map(|i| format!(r#"{{"id":"m{i}","efforts":["a","b","c","d","e","f","g","h","i","j"]}}"#)).collect();
    let Some(Msg::CliOpts(o)) = msg(&opts_line("ccli", &format!(r#"{{"models":[{}]}}"#, many.join(",")))) else { panic!() };
    assert_eq!((o.models.len(), o.models[0].efforts.len()), (16, 8));
    // 表示名: 制御・向きの字を消し・空白をまとめ・40 字まで
    let Some(Msg::CliOpts(o)) = msg(&opts_line("ccli", &format!(r#"{{"models":[{{"id":"a","name":"  A\u202eB\n\tC  {}"}}]}}"#, "あ".repeat(60)))) else { panic!() };
    assert_eq!(o.models[0].name.chars().count(), 40);
    assert!(o.models[0].name.starts_with("AB C あ"), "{:?}", o.models[0].name);

    // 行そのものが壊れていれば None
    assert_eq!(msg(&opts_line("bogus", "{}")), None);
    assert_eq!(msg(&opts_line("ccli", "[1]")), None, "最上位が object でない");
    assert_eq!(msg(&opts_line("ccli", "{ broken")), None);
    assert_eq!(msg("cli opts ccli ***"), None);
    assert_eq!(msg("cli opts ccli"), None);
    assert_eq!(msg(&format!("cli opts ccli {}", "A".repeat(8193))), None, "8192 字まで");
}

// ---------------------------------------------------------------- 能力

/// サーバーの普通の PC の能力（`Server.caps` の言葉）。
const CAPS_176: &str = "wheelf mod shift paste choices nl fb reply sayback zoomlink seen mates hint gest conv convsay files agents agentsro afiles slash model usage usage2 native nsay cxnote cxmodel clilive cliagy cliauth cliauth2";
/// サーバーの同じ PC（cliopts・clinew2 が増える）。
const CAPS_177: &str = "wheelf mod shift paste choices nl fb reply sayback zoomlink seen mates hint gest conv convsay files agents agentsro afiles slash model usage usage2 native nsay cxnote cxmodel clilive cliagy cliauth cliauth2 cliopts clinew2";

#[test]
fn caps_decide_what_can_be_done() {
    let c176 = caps(CAPS_176);
    assert!(c176.can_conv() && c176.can_say() && c176.can_files() && c176.can_reply() && c176.can_choose() && c176.can_hint() && c176.can_fb());
    assert!(c176.can_agents() && c176.can_scan_agents() && c176.can_cli() && c176.can_cli_agy() && c176.can_cli_auth() && c176.can_cli_auth2());
    assert!(!c176.can_cli_opts() && !c176.can_clinew2(), "1.76 の受け口は cli opts・new2 を知らない");
    assert_eq!(c176.sessions_level(), 10);
    let c177 = caps(CAPS_177);
    assert!(c177.can_cli_opts() && c177.can_clinew2());

    // 会話のパネルだけのサーバー（打てない）・会話のパネルが無いサーバー・caps が来る前
    let ro = caps("conv agentsro usage");
    assert!(ro.can_conv() && !ro.can_say() && !ro.can_files() && !ro.can_cli() && !ro.can_agents() && ro.can_scan_agents());
    assert_eq!(ro.sessions_level(), 1);
    let none = Caps::default();
    assert!(!none.can_conv() && !none.can_say() && !none.can_cli());
    assert_eq!(none.sessions_level(), 0);
    assert_eq!(caps("conv convsay clilive").sessions_level(), 7);
    assert_eq!(caps("conv convsay clilive cliagy").sessions_level(), 8);
    assert_eq!(caps("conv convsay clilive cliagy cliauth").sessions_level(), 9);
    assert_eq!(caps("conv native").sessions_level(), 4);
    assert_eq!(caps("conv native nsay convsay cxnote").sessions_level(), 6);
    assert_eq!(caps("conv agents").sessions_level(), 2);
    assert_eq!(caps("conv agents afiles").sessions_level(), 3);
    // clilive だけでは足りない（convsay も要る・conv も要る）
    assert!(!caps("clilive convsay").can_cli() && !caps("conv clilive").can_cli());
}

#[test]
fn allows_gates_every_command_by_caps() {
    let none = Caps::default();
    assert!(none.allows("ping"), "ping だけはいつも");
    for l in ["sessions 1", "watch -", "csay x y", "cli dirs", "agents", "fb x", "choose 1 0", "say 1 - x", "hint -", "usage", "unknowncmd", "move 1 1", ""] {
        assert!(!none.allows(l), "caps が来る前は送らない: {l:?}");
    }
    assert!(none.allows("sessions 0"), "やめるはいつも");

    let c176 = caps(CAPS_176);
    for l in [
        "sessions 10", "watch -", "front local_x", "csay a b", "say 1 - x", "choose 1 0", "hint -", "fb x", "fput 1 2 x", "fdat 1 0 x", "fend 1 x", "agents", "anew claude x",
        "usage", "usage2", "cli dirs", "cli new ccli a b", "cli perm a b y", "cli stop a",
    ] {
        assert!(c176.allows(l), "{l}");
    }
    assert!(!c176.allows("cli opts ccli"), "古い受け口へ cli opts は送らない（ng form で切られる）");
    assert!(!c176.allows("cli new2 ccli a - - ask b"));
    assert!(!c176.allows("cli bogus"), "知らない cli の子は送らない");
    assert!(!c176.allows("sessions 11") && !c176.allows("sessions x") && !c176.allows("sessions"));
    assert!(!c176.allows("move 1 1"), "PC 版が打たない命令は通さない");
    let c177 = caps(CAPS_177);
    assert!(c177.allows("cli opts ccli") && c177.allows("cli new2 ccli a - - ask b"));

    // 打てないサーバー: csay・say 以外の読む側は通る・打つ側は止まる
    let ro = caps("conv usage reply");
    assert!(ro.allows("sessions 1") && ro.allows("watch x") && ro.allows("front x") && ro.allows("usage"));
    assert!(!ro.allows("csay a b") && !ro.allows("cli dirs") && !ro.allows("fput 1 2 x") && !ro.allows("anew claude x"));
}

#[test]
fn built_commands_pass_the_gate_and_chan_signs_them() {
    let c = caps(CAPS_177);
    let mut chan = Chan::new("x7pro", [3u8; 32], "00112233445566778899aabbccddeeff");
    for cmd in [
        cmd_csay(LID_A, "続けて", true).unwrap(),
        cmd_cli_new("ccli", "C:/w", "x").unwrap(),
        cmd_cli_new2("ccli", "C:/w", Some("opus"), None, "plan", "x").unwrap(),
        cmd_cli_opts("ccli").unwrap(),
        cmd_cli_perm(LID_A, "p1", true).unwrap(),
        cmd_cli_stop(LID_A).unwrap(),
        cmd_anew("gemini", "x").unwrap(),
        cmd_choose(1, 0).unwrap(),
        cmd_fb("x").unwrap(),
        cmd_say(1, None, "x", false).unwrap(),
        cmd_hint(Some(1), false).unwrap(),
        cmd_fput(1, 1, "a").unwrap(),
        cmd_cli_dirs(),
        cmd_agents(),
    ] {
        assert!(c.allows(&cmd), "{cmd}");
        assert!(!cmd.contains('\n') && !cmd.contains("  "), "1 行・空の欄なし: {cmd}");
        let line = chan.line(&cmd, 1_700_000_000_000);
        // サーバーの読み: 端末名 通し番号 時刻 命令… 印
        let p: Vec<&str> = line.split(' ').collect();
        assert_eq!(p[0], "x7pro");
        assert_eq!(p[3..p.len() - 1].join(" "), cmd);
        assert_eq!(p[p.len() - 1].len(), 64);
    }
}

// ---------------------------------------------------------------- 「/」の一覧（サーバー）

#[test]
fn slash_command_line_and_gate() {
    assert_eq!(cmd_slash(Some(LID_A), None).unwrap(), format!("slash {LID_A} -"));
    assert_eq!(cmd_slash(Some(LID_A), Some("0123abcdef")).unwrap(), format!("slash {LID_A} 0123abcdef"));
    assert_eq!(cmd_slash(None, None).unwrap(), "slash - -", "会話の無い一覧");
    assert_eq!(cmd_slash(Some("x"), None), Err(CmdError::BadId));
    assert_eq!(cmd_slash(Some(LID_A), Some("XYZ")), Err(CmdError::BadId));
    let c = caps(CAPS_177);
    assert!(c.can_slash() && c.allows(&cmd_slash(Some(LID_A), None).unwrap()));
    assert!(!caps("conv convsay").allows("slash - -"), "slash を言わない受け口へは送らない");
    assert!(!caps("conv slash").allows("slash - -"), "打てない受け口は slash も言わない＝送らない");
}

#[test]
fn slash_lines_parse() {
    let body = format!("{},{},{},u {},{},{},b", "commit", b64("コミットする。"), b64("コミット 保存"), "context", b64("文脈"), b64(""));
    let m = msg(&format!("slash {LID_A} 0123456789 {body}")).unwrap();
    let Msg::Slash { lid, sig, items } = m else { panic!("{m:?}") };
    assert_eq!((lid.as_deref(), sig.as_deref()), (Some(LID_A), Some("0123456789")));
    let items = items.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!((items[0].name.as_str(), items[0].head.as_str(), items[0].keys.as_str(), items[0].kind), ("commit", "コミットする。", "コミット 保存", 'u'));
    assert_eq!((items[1].name.as_str(), items[1].keys.as_str(), items[1].kind), ("context", "", 'b'), "空の欄は . ");
    // 印が同じ＝中身の代わりに =
    assert_eq!(msg(&format!("slash {LID_A} 0123456789 =")), Some(Msg::Slash { lid: Some(LID_A.into()), sig: Some("0123456789".into()), items: None }));
    // 一覧が無い（エージェントの会話など）・会話の無い一覧
    assert_eq!(msg(&format!("slash {LID_A} - -")), Some(Msg::Slash { lid: Some(LID_A.into()), sig: None, items: Some(vec![]) }));
    assert!(matches!(msg(&format!("slash - 0123456789 {body}")), Some(Msg::Slash { lid: None, .. })));
    // 形の違う行は捨てる
    for bad in [
        format!("slash {LID_A} 0123456789"),
        format!("slash {LID_A} ZZZ {body}"),
        format!("slash {LID_A} 0123456789 a,b,c"),
        format!("slash {LID_A} 0123456789 bad name,{},{},u", b64("x"), b64("y")),
        format!("slash {LID_A} 0123456789 x,{},{},z", b64("x"), b64("y")),
        "slash x 0123456789 =".to_string(),
    ] {
        assert_eq!(msg(&bad), None, "{bad}");
    }
}

// ---------------------------------------------------------------- 新しい会話の画面の「/」（サーバー・caps clinew3）

#[test]
fn slash_new_command_gate_and_answer() {
    let dir = "C:/Users/x/作業";
    assert_eq!(cmd_slash_new("ccli", None, dir).unwrap(), format!("slash new:ccli - {}", b64(dir).trim_end_matches('=')));
    assert_eq!(cmd_slash_new("gcli", Some("0123456789"), "").unwrap(), "slash new:gcli 0123456789 -", "フォルダ無しは -");
    assert_eq!(cmd_slash_new("claude", None, dir), Err(CmdError::BadKind));
    assert_eq!(cmd_slash_new("xcli", Some("XYZ"), dir), Err(CmdError::BadId));
    assert_eq!(cmd_slash_new("xcli", None, "a\nb"), Err(CmdError::Control));
    // 送る口: clinew3（と cli new2・slash）を言うサーバーだけ。古いサーバーは形の外として接続ごと切る
    let line = cmd_slash_new("ccli", None, dir).unwrap();
    assert!(!caps(CAPS_177).allows(&line) && !caps(CAPS_177).can_clinew3(), "clinew3 を言わない受け口へは送らない");
    assert!(caps(&format!("{CAPS_177} clinew3")).allows(&line) && caps(&format!("{CAPS_177} clinew3")).can_clinew3());
    assert!(!caps("conv convsay slash clinew3").can_clinew3(), "CLI の会話（clinew2）が無ければ偽");
    assert!(caps(&format!("{CAPS_177} clinew3")).allows(&cmd_slash(Some(LID_A), None).unwrap()), "会話の一覧は今まで通り");
    // 答え: new:<種類> の行を読む（知らない種類は捨てる）
    let m = msg(&format!("slash new:xcli 0123456789 imagegen,{},{},u", b64("絵"), b64(""))).unwrap();
    assert!(matches!(&m, Msg::Slash { lid: Some(l), items: Some(v), .. } if l == "new:xcli" && v.len() == 1), "{m:?}");
    assert_eq!(msg("slash new:gcli - -"), Some(Msg::Slash { lid: Some("new:gcli".into()), sig: None, items: Some(vec![]) }));
    assert_eq!(msg("slash new:claude 0123456789 ="), None);
}

// ---------------------------------------------------------------- 複数の会話を同時に追う（サーバー・caps mwatch）

fn lid_n(n: u8) -> String {
    format!("local_0000000{n:x}-0000-4000-8000-00000000000{n:x}")
}

#[test]
fn watchset_shapes_limits_and_checks() {
    let (a, b, c, d, e) = (lid_n(10), lid_n(11), lid_n(12), lid_n(13), lid_n(14));
    assert_eq!(cmd_watchset::<&str>(&[]).unwrap(), "watchset -", "空＝全部やめる");
    assert_eq!(cmd_watchset(&[&a]).unwrap(), format!("watchset {a}"));
    assert_eq!(cmd_watchset(&[&a, &b, &c, &d]).unwrap(), format!("watchset {a} {b} {c} {d}"), "4 つまで");
    assert_eq!(cmd_watchset(&[&a, &b, &c, &d, &e]), Err(CmdError::TooLong), "5 つは送らない");
    assert_eq!(cmd_watchset(&[&a, &b, &a]), Err(CmdError::BadId), "重なりは送らない");
    assert_eq!(cmd_watchset(&["local_x"]), Err(CmdError::BadId));
    assert_eq!(cmd_watchset(&[a.as_str(), "-"]), Err(CmdError::BadId), "- は集合の中に混ぜない");
    assert_eq!(cmd_watchset(&[a.to_uppercase()]), Err(CmdError::BadId));
    // サーバーの check_args が読める形（Vec<String> でも通る）
    assert_eq!(cmd_watchset(&vec![a.clone(), b.clone()]).unwrap(), format!("watchset {a} {b}"));
}

#[test]
fn mwatch_gates_watchset_and_old_servers_only_get_watch() {
    let (a, b) = (lid_n(10), lid_n(11));
    let old = caps("conv convsay");
    let new = caps("conv convsay mwatch");
    assert!(!old.can_mwatch() && new.can_mwatch());
    assert!(!old.allows(&format!("watchset {a} {b}")), "mwatch を言わない受け口へ watchset は送らない（ng form で切られる）");
    assert!(old.allows(&format!("watch {a}")), "watch は今まで通り");
    assert!(new.allows(&format!("watchset {a} {b}")) && new.allows(&format!("watchset {a}")) && new.allows("watchset -"));
    assert!(new.allows(&format!("watch {a}")), "新しい受け口にも watch は通る");
    assert!(!new.allows("watchset"), "引数なしは送らない");
    assert!(!new.allows(&format!("watchset {a} {b} {a} {b} {a}")), "5 つは送らない");
    assert!(!caps("mwatch").allows(&format!("watchset {a}")), "conv が無ければ会話の板が無い");
    assert!(!Caps::default().allows("watchset -"));
}

#[test]
fn epochs_route_each_epoch_to_its_conversation() {
    let (a, b, c) = (lid_n(10), lid_n(11), lid_n(12));
    let mut e = Epochs::default();
    assert_eq!(e.lid_of(1), None, "始めの行の前の番は捨てる");
    e.start(&a, 1, true);
    e.start(&b, 2, true);
    e.start(&c, 3, true);
    assert_eq!((e.lid_of(1), e.lid_of(2), e.lid_of(3), e.lid_of(4)), (Some(a.as_str()), Some(b.as_str()), Some(c.as_str()), None));
    assert!(e.has(&a) && e.has(&b) && !e.has(&lid_n(13)));
    // 始め直し: 同じ会話は新しい番に替わり、古い番の塊は捨てる・ほかの会話は動かない
    e.start(&b, 7, true);
    assert_eq!((e.lid_of(2), e.lid_of(7), e.lid_of(1)), (None, Some(b.as_str()), Some(a.as_str())));
    assert_eq!(e.len(), 3);
    // 同じ番を別の会話が名乗ったら新しい方
    e.start(&c, 1, true);
    assert_eq!((e.lid_of(1), e.has(&a)), (Some(c.as_str()), false));
    // 集合から外れた会話を捨てる
    e.keep(|l| l == b);
    assert_eq!((e.len(), e.lid_of(7)), (1, Some(b.as_str())));
    e.clear();
    assert!(e.is_empty());
    // 古いサーバー（1 本の接続に 1 会話）は、新しい始めの行で前の会話が止まる
    e.start(&a, 1, false);
    e.start(&b, 2, false);
    assert_eq!((e.lid_of(1), e.lid_of(2), e.len()), (None, Some(b.as_str()), 1));
}

// ---------------------------------------------------------------- サーバー（cliall・clisay）

#[test]
fn cliall_takes_only_the_five_days_the_receiver_knows() {
    for (d, line) in [(0, "cliall 0"), (1, "cliall 1"), (3, "cliall 3"), (7, "cliall 7"), (30, "cliall 30")] {
        assert_eq!(cmd_cliall(d).unwrap(), line);
    }
    for d in [2, 4, 14, 31, 365] {
        assert_eq!(cmd_cliall(d), Err(CmdError::BadValue), "{d}");
    }
    assert_eq!(CLI_ALL_DAYS, [0, 1, 3, 7, 30]);
}

#[test]
fn cliall_is_said_only_to_a_receiver_that_has_cliallsel() {
    let c = caps("conv convsay clilive cliallsel");
    assert!(c.can_cli_all_sel());
    for d in CLI_ALL_DAYS {
        assert!(c.allows(&cmd_cliall(d).unwrap()), "{d}");
    }
    // 選び肢の外・形の違う行は通さない（サーバーは ng form で接続ごと切る）
    for l in ["cliall", "cliall 2", "cliall 30 1", "cliall x", "cliall -1", "cliall 07"] {
        assert!(!c.allows(l), "{l:?}");
    }
    // 言わないサーバー（古い版・Linux の conv-serve）へは送らない
    let old = caps(CAPS_177);
    assert!(!old.can_cli_all_sel() && !old.allows("cliall 0") && !old.allows("cliall 7"));
    assert!(!caps("cliallsel").can_cli_all_sel() && !Caps::default().allows("cliall 0"), "会話の板が無ければ言えない");
}

#[test]
fn clisay_1_is_said_per_connection_only_to_a_server_that_has_clisay() {
    assert_eq!(cmd_clisay(true), "clisay 1");
    assert_eq!(cmd_clisay(false), "clisay 0");
    let c = caps("conv convsay clilive clisay");
    assert!(c.allows("clisay 1") && c.allows("clisay 0"));
    for l in ["clisay", "clisay 2", "clisay 1 1", "clisay x", "clisay 01"] {
        assert!(!c.allows(l), "0・1 以外は受け口が接続ごと切る＝送らない: {l:?}");
    }
    assert!(!caps(CAPS_177).allows("clisay 1"), "言わない受け口へは送らない");
    assert!(!caps("conv clisay").allows("clisay 1"), "打てない受け口は言えない");
}

#[test]
fn cli_say_unsafe_matches_the_servers_check() {
    for ok in ["続けて", "テストして", "a / b", "メール a@b.c を直す", "1 行目だけ", "全角の！は途中なら良い", "c# の話"] {
        assert!(!cli_say_unsafe(ok), "{ok:?}");
    }
    for bad in [
        "", "  ", "1行目\n2行目", "a\rb", "/clear", " @file", "!ls", "#メモ", "／全角", "＠全角", "！全角", "＃全角", "\u{3000}/x", "a\u{7f}b", "a\u{85}b", "a\u{9f}b", "a\u{7}b",
    ] {
        assert!(cli_say_unsafe(bad), "{bad:?}");
    }
    // 2 行目の頭だけが命令でも、改行が入るので止まる
    assert!(cli_say_unsafe("ふつう\n!rm"));
}

#[test]
fn clisay_is_a_cap_on_top_of_convsay() {
    let c = caps("conv convsay clilive clisay");
    assert!(c.can_cli_say() && c.can_say());
    assert!(!caps(CAPS_177).can_cli_say(), "言わない受け口は今まで通り閲覧のみ");
    assert!(!caps("conv clisay").can_cli_say(), "打てない受け口（convsay なし）は言えない");
    // 命令は今の csay のまま（新しい命令は無い）
    assert!(c.allows(&cmd_csay(LID_A, "続けて", false).unwrap()));
}

// ---------------------------------------------------------------- サーバー（clisay2・印 b のカードの 📎 と「/」）

#[test]
fn clisay2_is_a_cap_on_top_of_clisay() {
    assert!(caps("conv convsay clilive clisay clisay2").can_cli_say2());
    assert!(!caps("conv convsay clilive clisay").can_cli_say2(), "言わない受け口は今まで通り");
    assert!(!caps("conv convsay clilive clisay2").can_cli_say2(), "clisay が無ければ言えない");
}

#[test]
fn cli_say_unsafe2_lets_listed_slash_and_attach_lines_through() {
    let listed = |n: &str| matches!(n, "review" | "ui-check");
    let ok = |t: &str| !cli_say_unsafe2(t, listed);
    // 今まで通り通る物
    for t in ["続けて", "a / b", "メール a@b.c を直す", "c# の話", "添付: C:/x/a.png", "見て\n添付: C:/x/a.png", "見て\n添付: C:/x/a.png\n添付: C:/x/b.png", "添付: a\n添付: b"] {
        assert!(ok(t), "{t:?}");
    }
    // 一覧にある「/名前」（頭に空白なし）・＋添付
    for t in ["/review", "/review これを見て", "/ui-check\n添付: C:/x/a.png", "/review 見て\n添付: C:/x/a.png\n添付: C:/x/b.png"] {
        assert!(ok(t), "{t:?}");
    }
    // 止める物: 一覧に無い・空の名前・頭に空白・全角・ほかの頭の記号・添付でない 2 行目・中身の無い添付・頭に空白の添付・2 行目の頭の / @ ! #
    for t in [
        "/clear", "/", "/ review", " /review", "／review", "@file", "!ls", "#メモ", "＃全角", "", "  ", "a\rb", "a\u{7f}b", "a\u{85}b",
        "見て\n2 行目", "見て\n添付:", "見て\n添付: ", "見て\n 添付: x", "見て\n添付:x", "見て\n/review", "見て\n@a", "見て\n!a", "見て\n#a", "見て\n添付: a\n続き", "見て\n\n添付: a",
        "/review\n/review",
    ] {
        assert!(cli_say_unsafe2(t, listed), "{t:?}");
    }
    // 一覧が空（何も無い）なら「/」は全部止まる
    assert!(cli_say_unsafe2("/review", |_| false));
    assert!(!cli_say_unsafe2("添付: a", |_| false));
}

// ---------------------------------------------------------------- サーバー（clisaynl・改行を空白につないで打つ）

#[test]
fn clisaynl_is_a_cap_on_top_of_clisay() {
    assert!(caps("conv convsay clilive clisay clisaynl").can_cli_say_nl());
    assert!(!caps("conv convsay clilive clisay").can_cli_say_nl(), "言わない受け口は今まで通り改行を止める");
    assert!(!caps("conv convsay clilive clisaynl").can_cli_say_nl(), "clisay が無ければ言えない");
}

#[test]
fn cli_say_unsafe_nl_lets_newlines_through_but_stops_each_line_head() {
    for ok in ["続けて", "1 行目\n2 行目", "1 行目\n\n3 行目", "a / b\nメール a@b.c", "添付: C:/x/a.png\n添付: C:/x/b.png"] {
        assert!(!cli_say_unsafe_nl(ok, None), "{ok:?}");
    }
    for bad in ["", "  ", "a\rb", "a\u{7f}b", "a\u{85}b", "/clear", "1\n/x", "1\n @x", "1\n!x", "1\n#x", "1\n／x", "＃x"] {
        assert!(cli_say_unsafe_nl(bad, None), "{bad:?}");
    }
    // clisay2 のサーバー: 1 行目の「/一覧にある名前」だけ通す
    let listed = |n: &str| n == "review";
    assert!(!cli_say_unsafe_nl("/review 見て\n続き", Some(&listed)));
    assert!(cli_say_unsafe_nl("/clear\n続き", Some(&listed)) && cli_say_unsafe_nl("見て\n/review", Some(&listed)) && cli_say_unsafe_nl("/", Some(&listed)));
}

#[test]
fn clisaynl2_is_a_cap_on_top_of_clisaynl() {
    assert!(caps("conv convsay clilive clisay clisaynl clisaynl2").can_cli_say_nl2());
    assert!(!caps("conv convsay clilive clisay clisaynl").can_cli_say_nl2(), "clisaynl だけの受け口は今まで通り");
    assert!(!caps("conv convsay clilive clisay clisaynl2").can_cli_say_nl2(), "clisaynl が無ければ言えない");
    assert!(!caps("conv convsay clilive clisaynl clisaynl2").can_cli_say_nl2(), "clisay が無ければ言えない");
}

#[test]
fn cli_say_unsafe_nl2_stops_only_the_first_line_head() {
    // 2 行目からの頭の / @ ! # は通る（サーバーが貼り付けの中の改行のまま打つ）
    for ok in ["続けて", "見て\n/review", "見て\n  @x", "見て\n！ls\n#メモ", "見て\n\n＃全角", "\n\n見て\n/x", "添付: C:/x/a.png\n添付: C:/x/b.png", "a / b\nメール a@b.c"] {
        assert!(!cli_say_unsafe_nl2(ok, None), "{ok:?}");
    }
    // 1 行目の頭・空・CR・制御の字は止める
    for bad in ["", "  ", "\n \n", "#メモ\n見て", "@x\n見て", "!ls", "＃x", "\n\n#メモ\n見て", "a\rb", "見て\n/x\u{7f}", "a\u{85}b\n/c"] {
        assert!(cli_say_unsafe_nl2(bad, None), "{bad:?}");
    }
    // 空白の後が「/」の文はサーバーが 1 行につなぐ＝全部の行を止める（clisay2 の一覧にある 1 行目は通す）
    let listed = |n: &str| n == "review";
    assert!(cli_say_unsafe_nl2("/clear\n続き", None) && cli_say_unsafe_nl2("/review x\n/clear", Some(&listed)) && cli_say_unsafe_nl2(" /x\n見て\n#a", None));
    assert!(cli_say_unsafe_nl2("/review x\n#メモ", Some(&listed)) && cli_say_unsafe_nl2("/nothing\n続き", Some(&listed)));
    assert!(!cli_say_unsafe_nl2("/review 見て\n続き", Some(&listed)));
    // clisaynl だけの古いサーバー（cli_say_unsafe_nl）は今まで通り全部の行を止める
    assert!(cli_say_unsafe_nl("見て\n/review", None) && cli_say_unsafe_nl("見て\n！ls\n#メモ", None));
}

// ---------------------------------------------------------------- サーバーの表の種類（caps cliacp・cli kinds）

#[test]
fn cli_kinds_line_and_the_cliacp_gate() {
    // 種類の形＝サーバーの ACP_KIND_RE（末尾が cli）
    for ok in ["ccli", "xcli", "gcli", "gemcli", "qwencli", "goosecli", "a1cli", "abcdefghijkcli"] {
        assert!(is_live_kind(ok), "{ok}");
    }
    for bad in ["cli", "claude", "gemini", "Gemcli", "1xcli", "abcdefghijklcli", "gem-cli", "gemcl"] {
        assert!(!is_live_kind(bad), "{bad}");
    }
    // サーバー（pc_remote.py の cli_kinds_line）が作る形
    let l = format!("cli kinds ccli,{},claude,B5532A,F6A284 gcli,{},gemini,2B57B8,9DB8F5 gemcli,{},gemcli,1558B0,8AB4F8",
                    b64("Claude"), b64("Antigravity"), b64("Gemini"));
    let Some(Msg::CliKinds(v)) = msg(&l) else { panic!("{l}") };
    assert_eq!(v.iter().map(|k| k.kind.as_str()).collect::<Vec<_>>(), ["ccli", "gcli", "gemcli"], "受け口の並び");
    assert_eq!(v[2], CliKindInfo { kind: "gemcli".into(), name: "Gemini".into(), src: "gemcli".into(), light: [0x15, 0x58, 0xB0], dark: [0x8A, 0xB4, 0xF8] });
    for bad in [
        format!("cli kinds gemini,{},gemini,1558B0,8AB4F8", b64("x")),     // 種類の形
        format!("cli kinds gemcli,{},gemcli,1558B,8AB4F8", b64("x")),      // 色の桁
        format!("cli kinds gemcli,{},Gem,1558B0,8AB4F8", b64("x")),        // 担当の形
        format!("cli kinds gemcli,{},gemcli,1558B0,8AB4F8", b64("a\tb")),  // 制御の字
        "cli kinds gemcli,.,gemcli,1558B0,8AB4F8".to_string(),              // 空の名前
        format!("cli kinds gemcli,{0},gemcli,1558B0,8AB4F8 gemcli,{0},gemcli,1558B0,8AB4F8", b64("x")),   // 重なり
        "cli kinds".to_string(),
    ] {
        assert_eq!(msg(&bad), None, "{bad}");
    }
    // 知らない種類でも cli dirs・cli newed・新しい会話の「/」は読む
    let Some(Msg::CliDirs(d)) = msg(&format!("cli dirs ccli,gemcli!,qwencli {},{}", b64("a"), b64("C:/a"))) else { panic!() };
    assert_eq!(d.kinds.iter().map(|k| (k.kind.as_str(), k.auth)).collect::<Vec<_>>(), [("ccli", CliAuth::Ready), ("gemcli", CliAuth::NoLogin), ("qwencli", CliAuth::Ready)]);
    assert!(matches!(msg(&format!("cli newed gemcli {LID_A} ok")), Some(Msg::CliNewed { ref kind, .. }) if kind == "gemcli"));
    assert_eq!(msg("slash new:gemcli - -"), Some(Msg::Slash { lid: Some("new:gemcli".into()), sig: None, items: Some(vec![]) }));
    assert_eq!(msg("slash new:gemini - -"), None, "末尾が cli でない種類は読まない");
    assert_eq!(cmd_cli_opts("gemcli").unwrap(), "cli opts gemcli");
    assert!(cmd_cli_new2("qwencli", "C:/w", Some("m1"), None, "ask", "x").unwrap().starts_with("cli new2 qwencli "));
    // cliacp 1 は caps に cliacp のサーバーだけ（言わないサーバーは知らない命令で接続ごと切る）
    let new = caps("conv convsay clilive cliagy cliacp");
    assert!(new.can_cli_acp() && new.allows(CMD_CLIACP));
    assert_eq!(CMD_CLIACP, "cliacp 1");
    assert!(!new.allows("cliacp 0") && !new.allows("cliacp"));
    let old = caps("conv convsay clilive cliagy");
    assert!(!old.can_cli_acp() && !old.allows(CMD_CLIACP));
    assert!(!caps("conv cliacp").can_cli_acp(), "CLI の会話の無い受け口");
}

// ---------------------------------------------------------------- 種類ごとの「できる事の表」（caps clicap・cap <種類> <鍵>=<値> …）

fn cap_keys(l: &str) -> Option<(String, Vec<(String, CapVal)>)> {
    match msg(l) {
        Some(Msg::CliCap { kind, keys }) => Some((kind, keys)),
        Some(o) => panic!("{l} -> {o:?}"),
        None => None,
    }
}

fn word(s: &str) -> CapVal {
    CapVal::Word(s.to_string())
}

#[test]
fn cap_line_reads_known_keys_and_drops_the_rest() {
    // サーバーが出す形（段①の 2 鍵）
    let (kind, keys) = cap_keys("cap gcli login=agy usg=agy").unwrap();
    assert_eq!(kind, "gcli");
    assert_eq!(keys, vec![("login".to_string(), word("agy")), ("usg".to_string(), word("agy"))]);
    // 語は - も（無し）・鍵の順は行の順・行の頭の cap だけでは鍵の無い行
    assert_eq!(cap_keys("cap curcli login=- usg=acp").unwrap().1, vec![("login".to_string(), word("-")), ("usg".to_string(), word("acp"))]);
    assert_eq!(cap_keys("cap qwencli").unwrap(), ("qwencli".to_string(), vec![]));
    // 知らない鍵は捨てる（後の段の鍵・形の合わない鍵・= の無い飾り・空の値）
    let (_, k) = cap_keys("cap ccli sideways=1 login=claude zzz=1 Login=codex usg=claude junk =x a= 9x=1 usg2").unwrap();
    assert_eq!(k, vec![("login".to_string(), word("claude")), ("usg".to_string(), word("claude"))]);
    // 同じ鍵が 2 度来たら先の方・空白が重なっても読める
    assert_eq!(cap_keys("cap xcli login=codex  login=agy").unwrap().1, vec![("login".to_string(), word("codex"))]);
}

#[test]
fn cap_line_type_mismatch_drops_only_that_key() {
    // 語は [a-z0-9_-]{1,16}（大文字・17 字・空・= を含む値は型違い＝その鍵だけ無し扱い）
    let (_, k) = cap_keys("cap gcli login=AGY usg=agy").unwrap();
    assert_eq!(k, vec![("usg".to_string(), word("agy"))]);
    let (_, k) = cap_keys(&format!("cap gcli login={} usg=a=b", "a".repeat(17))).unwrap();
    assert!(k.is_empty(), "{k:?}");
    let (_, k) = cap_keys(&format!("cap gcli login={}", "a".repeat(16))).unwrap();
    assert_eq!(k, vec![("login".to_string(), word(&"a".repeat(16)))]);
    assert!(cap_keys("cap gcli login=").unwrap().1.is_empty());
    assert!(cap_keys("cap gcli login=a,b").unwrap().1.is_empty(), "語にリストの , は入らない");
}

/// 段③の鍵: perm・pk・ask（語のリスト）と pd_ask_t・pd_auto_t・pd_plan_t（文）。型の違う値はその鍵だけ無し・文は鍵名が _t の物だけ・戻して 120 字まで。
#[test]
fn cap_line_reads_the_permission_keys_and_descriptions() {
    let b = |s: &str| URL_SAFE_NO_PAD.encode(s.as_bytes());
    let list = |v: &[&str]| CapVal::List(v.iter().map(|s| s.to_string()).collect());
    let line = format!(
        "cap ccli login=claude usg=claude perm=ask,auto,plan pk=allow_once,allow_session,allow_always,reject_once,reject_always ask=choice,text,multi pd_ask_t={} pd_auto_t={} pd_plan_t={}",
        b("毎回聞く"),
        b("AI が判断して進めます"),
        b("計画だけ")
    );
    let (kind, k) = cap_keys(&line).unwrap();
    assert_eq!(kind, "ccli");
    let get = |n: &str| k.iter().find(|(x, _)| x == n).map(|(_, v)| v.clone());
    assert_eq!(get("perm"), Some(list(&["ask", "auto", "plan"])));
    assert_eq!(get("pk"), Some(list(&["allow_once", "allow_session", "allow_always", "reject_once", "reject_always"])));
    assert_eq!(get("ask"), Some(list(&["choice", "text", "multi"])));
    assert_eq!(get("pd_auto_t"), Some(CapVal::Text("AI が判断して進めます".into())));
    assert_eq!(get("pd_ask_t"), Some(CapVal::Text("毎回聞く".into())));
    assert_eq!(get("pd_plan_t"), Some(CapVal::Text("計画だけ".into())));
    assert_eq!(k.len(), 8, "{k:?}");
    // ask は - （問いを出さない）も読める
    assert_eq!(cap_keys("cap gcli ask=-").unwrap().1, vec![("ask".to_string(), list(&["-"]))]);
    // 型違い: 大文字の語・空・空の語を含むリスト・文でない（base64 でない）説明は、その鍵だけ捨てる
    assert!(cap_keys("cap gcli perm=ask,AUTO pk= ask=choice,,text pd_auto_t=!!!").unwrap().1.is_empty());
    // 説明は戻して 120 字まで（121 字はその鍵だけ捨てる・1 行 900 字の中に収まる長さで）
    let (_, k) = cap_keys(&format!("cap gcli pd_ask_t={}", b(&"あ".repeat(121)))).unwrap();
    assert!(k.is_empty(), "{k:?}");
    let (_, k) = cap_keys(&format!("cap gcli pd_plan_t={}", b(&"あ".repeat(120)))).unwrap();
    assert!(matches!(&k[..], [(n, CapVal::Text(t))] if n == "pd_plan_t" && t.chars().count() == 120), "{k:?}");
    // 知らない語（サーバーが新しい）は語として読める＝端末の使う所で捨てる（読みでは落とさない）
    assert_eq!(cap_keys("cap gcli perm=ask,future").unwrap().1, vec![("perm".to_string(), list(&["ask", "future"]))]);
}

/// 段⑤の鍵: side・topen・sl・orch（語のリスト）・diff・plan・stop・files（真偽）・mdl・cont・q（語）。型違いはその鍵だけ捨てる。
#[test]
fn cap_line_reads_the_step5_keys_by_type() {
    let list = |v: &[&str]| CapVal::List(v.iter().map(|s| s.to_string()).collect());
    let line = "cap ccli side=ctx,todo,term diff=1 plan=1 topen=attach,resume,fork mdl=table sl=new,conv cont=resume orch=- stop=1 files=1 q=srv";
    let (kind, k) = cap_keys(line).unwrap();
    assert_eq!(kind, "ccli");
    let get = |n: &str| k.iter().find(|(x, _)| x == n).map(|(_, v)| v.clone());
    assert_eq!(get("side"), Some(list(&["ctx", "todo", "term"])));
    assert_eq!(get("diff"), Some(CapVal::Bool(true)));
    assert_eq!(get("plan"), Some(CapVal::Bool(true)));
    assert_eq!(get("topen"), Some(list(&["attach", "resume", "fork"])));
    assert_eq!(get("mdl"), Some(word("table")));
    assert_eq!(get("sl"), Some(list(&["new", "conv"])));
    assert_eq!(get("cont"), Some(word("resume")));
    assert_eq!(get("orch"), Some(list(&["-"])));
    assert_eq!(get("stop"), Some(CapVal::Bool(true)));
    assert_eq!(get("files"), Some(CapVal::Bool(true)));
    assert_eq!(get("q"), Some(word("srv")));
    assert_eq!(k.len(), 11, "{k:?}");
    // 型違い: 真偽が 0|1 でない・語が大文字・リストに空の語は、その鍵だけ捨てる（残りは読む）
    let (_, k) = cap_keys("cap gcli diff=2 plan=yes side=ctx,,term mdl=TABLE orch=boost,swarm stop=0").unwrap();
    assert_eq!(k, vec![("orch".to_string(), list(&["boost", "swarm"])), ("stop".to_string(), CapVal::Bool(false))]);
}

#[test]
fn cap_line_drops_the_whole_line_only_for_bad_kind_or_limits() {
    // 種類名が cli kinds の種類の形に合わない
    for bad in ["cap gemini login=agy", "cap Gemcli login=agy", "cap cli login=agy", "cap 1xcli", "cap", "cap abcdefghijklcli login=agy"] {
        assert_eq!(msg(bad), None, "{bad}");
    }
    // 32 鍵までは読む（33 鍵は行ごと捨てる・飾りも数える）
    let ok: String = (0..32).map(|i| format!(" k{i}=1")).collect();
    assert!(cap_keys(&format!("cap gcli{ok}")).is_some());
    assert_eq!(msg(&format!("cap gcli{ok} k32=1")), None);
    // 1 行 900 字まで（ちょうどは読む・1 字超えで行ごと捨てる）
    let head = "cap gcli login=agy ";
    let pad = |n: usize| format!("{head}{}", "z".repeat(n));
    assert!(cap_keys(&pad(900 - head.len())).is_some());
    assert_eq!(msg(&pad(900 - head.len() + 1)), None);
}

#[test]
fn cap_grammar_for_every_value_type_with_a_test_table() {
    use CapType::*;
    let table: &[(&str, CapType)] = &[("on", Bool), ("w", Word), ("n", Num), ("hint_t", Text), ("ls", List), ("bad_t", Word), ("txt", Text)];
    let b = |s: &str| URL_SAFE_NO_PAD.encode(s.as_bytes());
    let read = |l: &str| match parse_cap_with(&l.split(' ').collect::<Vec<_>>(), table) {
        Some(Msg::CliCap { keys, .. }) => keys,
        o => panic!("{l} -> {o:?}"),
    };
    let one = |l: &str| read(l).into_iter().next().map(|(_, v)| v);
    // 真偽 0|1
    assert_eq!(one("cap gcli on=1"), Some(CapVal::Bool(true)));
    assert_eq!(one("cap gcli on=0"), Some(CapVal::Bool(false)));
    for bad in ["on=2", "on=true", "on=01", "on="] {
        assert_eq!(one(&format!("cap gcli {bad}")), None, "{bad}");
    }
    // 数 0〜9999
    assert_eq!(one("cap gcli n=0"), Some(CapVal::Num(0)));
    assert_eq!(one("cap gcli n=9999"), Some(CapVal::Num(9999)));
    for bad in ["n=10000", "n=-1", "n=1.5", "n=a", "n="] {
        assert_eq!(one(&format!("cap gcli {bad}")), None, "{bad}");
    }
    // リスト（語を , で）
    assert_eq!(one("cap gcli ls=a,b-1,c_2"), Some(CapVal::List(vec!["a".into(), "b-1".into(), "c_2".into()])));
    for bad in ["ls=a,,b", "ls=a,B", "ls=,"] {
        assert_eq!(one(&format!("cap gcli {bad}")), None, "{bad}");
    }
    // 文＝鍵名が _t で終わる物だけ・b64url パディングなし・UTF-8・戻して 120 字まで
    assert_eq!(one(&format!("cap gcli hint_t={}", b("こんにちは"))), Some(CapVal::Text("こんにちは".into())));
    assert_eq!(one(&format!("cap gcli hint_t={}", b(&"あ".repeat(120)))).map(|v| matches!(v, CapVal::Text(_))), Some(true));
    assert_eq!(one(&format!("cap gcli hint_t={}", b(&"あ".repeat(121)))), None, "戻して 121 字");
    assert_eq!(one(&format!("cap gcli hint_t={}=", b("a"))), None, "パディングは受けない");
    assert_eq!(one("cap gcli hint_t=!!!"), None);
    assert_eq!(one("cap gcli hint_t=."), None, "空の文は無し扱い");
    assert_eq!(one(&format!("cap gcli hint_t={}", URL_SAFE_NO_PAD.encode([0xffu8, 0xfe]))), None, "UTF-8 でない");
    assert_eq!(one(&format!("cap gcli txt={}", b("a"))), None, "_t で終わらない鍵は文にしない");
    assert_eq!(one("cap gcli bad_t=ok"), None, "_t で終わる鍵は文だけ");
    // 型違いの鍵が混ざっても、ほかの鍵は読める
    assert_eq!(read("cap gcli on=2 w=ok n=3"), vec![("w".to_string(), word("ok")), ("n".to_string(), CapVal::Num(3))]);
    // 本物の表（CAP_KEYS）の鍵は語だけ・文の鍵は _t で終わる物だけ
    for (k, t) in CAP_KEYS {
        assert_eq!(*t == CapType::Text, k.ends_with("_t"), "{k}");
    }
}

#[test]
fn clicap_gate_follows_the_cliacp_way() {
    let new = caps("conv convsay clilive cliagy cliacp clicap");
    assert!(new.can_clicap() && new.allows(CMD_CLICAP));
    assert_eq!(CMD_CLICAP, "clicap 1");
    assert!(!new.allows("clicap 0") && !new.allows("clicap") && !new.allows("clicap 1 x"));
    // caps に clicap の無いサーバーには言わない（cliacp だけでも言わない・綴りの似た cliacp とは別の語）
    let old = caps("conv convsay clilive cliagy cliacp");
    assert!(!old.can_clicap() && !old.allows(CMD_CLICAP) && old.allows(CMD_CLIACP));
    assert!(!caps("conv convsay clilive cliagy").can_clicap());
    assert!(!caps("conv clicap").can_clicap(), "CLI の会話の無い受け口");
    assert!(!caps("").allows(CMD_CLICAP), "caps が来る前は何も言わない");
}

// ---------------------------------------------------------------- 会話のカードごとの「できる事」（caps clicap・can <local_id> <語,…|->）

fn can_of(l: &str) -> Option<(String, CliCan)> {
    match msg(l) {
        Some(Msg::CliCan { lid, can }) => Some((lid, can)),
        Some(o) => panic!("{l} -> {o:?}"),
        None => None,
    }
}

#[test]
fn can_line_reads_the_twelve_words_and_drops_unknown_ones() {
    // サーバーが出す形: 12 語の全部（sug は以前の段①・proj は以前の手で分けるプロジェクト・arch は以前の会話のアーカイブ）
    let (lid, c) = can_of(&format!("can {LID_A} send,via_orca,via_borrow,slash,model,topen,perm,stop,files,sug,proj,arch")).unwrap();
    assert_eq!(lid, LID_A);
    assert_eq!(c, CliCan { send: true, via_orca: true, via_borrow: true, slash: true, model: true, topen: true, perm: true, stop: true, files: true, sug: true, proj: true, arch: true });
    // 来なかった語は偽（1 語だけ）
    assert_eq!(can_of(&format!("can {LID_B} send")).unwrap().1, CliCan { send: true, ..CliCan::default() });
    assert_eq!(can_of(&format!("can {LID_B} files,perm")).unwrap().1, CliCan { files: true, perm: true, ..CliCan::default() });
    // 語が無いカードは `-`＝全部偽
    assert_eq!(can_of(&format!("can {LID_A} -")).unwrap().1, CliCan::default());
    // 知らない語（サーバーが新しい・設計の `ro`）は捨てて、知っている語は読む・同じ語が 2 度来ても 1 つ
    assert_eq!(can_of(&format!("can {LID_A} send,ro,future_word2,send,stop")).unwrap().1, CliCan { send: true, stop: true, ..CliCan::default() });
    assert_eq!(can_of(&format!("can {LID_A} zzz")).unwrap().1, CliCan::default(), "知らない語だけ＝全部偽");
}

#[test]
fn can_line_with_a_bad_shape_is_dropped_whole() {
    let ok = |l: String| assert!(can_of(&l).is_some(), "{l}");
    let ng = |l: String| assert_eq!(msg(&l), None, "{l}");
    // カードの番号の形・欄の数
    ng(format!("can local_zz send"));
    ng(format!("can {} send", LID_A.to_uppercase()));
    ng(format!("can {LID_A}"));
    ng(format!("can {LID_A} send stop"));
    ng("can".to_string());
    ng(format!("can - send"));
    // 語の形（空の語・大文字・17 字・記号）は行ごと捨てる
    for bad in ["send,,stop", ",send", "send,", "Send", "send,STOP", "send;stop", "send,a-b", "-,send", "send,-", "a234567890123456x"] {
        ng(format!("can {LID_A} {bad}"));
    }
    ok(format!("can {LID_A} {}", "a".repeat(16)));
    // 1 行 900 字（ちょうどは読む・1 字超えで行ごと捨てる）
    // 語は 16 字までなので、「,＋15 字までの語」（最大 16 字）の塊を足して、ちょうどの長さへ合わせる（残り 1 字の塊は作らない）
    let head = format!("can {LID_A} send");
    let build = |total: usize| {
        let mut s = head.clone();
        while s.len() < total {
            let rem = total - s.len();
            let chunk = if rem <= 16 { rem } else if rem == 17 { 15 } else { 16 };
            s.push(',');
            s.push_str(&"w".repeat(chunk - 1));
        }
        s
    };
    assert_eq!(build(900).len(), 900);
    ok(build(900));
    ng(build(901));
}

#[test]
fn can_line_flows_through_the_gate_of_clicap_like_cap() {
    // proto::parse は can を読む（署名を外した本文）・caps の clicap の有無は端末（PcState）が見る
    assert!(matches!(parse(&format!("can {LID_A} send")), Some(Msg::CliCan { .. })));
    assert_eq!(parse(&format!("cann {LID_A} send")), None, "綴りの似た別の語");
    assert_eq!(parse(&format!("cap {LID_A} send")), None, "cap は種類（cli kinds の形）を取る");
}

// ---------------------------------------------------------------- 新しいフォルダを作る（caps climkdir・cli mkdir・cli mkdird）

#[test]
fn folder_name_rules() {
    let (kana100, emoji50, kana101, emoji51) = ("あ".repeat(100), "😀".repeat(50), "あ".repeat(101), "😀".repeat(51));
    for ok in ["temp2", "my-temp", "tmp1", "fleet", "fleetwork", "xfleet-work", "templates", "新しいフォルダ", "proj", "a b", "a.b", "a-b_c", "ＡＢＣ", "CONSOLE", "COM10", "COM0", "LPT", "console2", "a..b", "1", "con_", "AUXILIARY", "a b.c", "日本語 フォルダ", "ı", "a\u{3000}", kana100.as_str(), emoji50.as_str()] {
        assert_eq!(check_folder_name(ok), Ok(()), "{ok:?}");
    }
    use FolderNameError::*;
    let bad: Vec<(&str, FolderNameError)> = vec![
        ("", Empty),
        (kana101.as_str(), TooLong),
        (emoji51.as_str(), TooLong), // UTF-16 で 102
        ("a/b", Separator),
        ("a\\b", Separator),
        ("/", Separator),
        ("a<b", BadChar),
        ("a>b", BadChar),
        ("a:b", BadChar),
        ("a\"b", BadChar),
        ("a|b", BadChar),
        ("a?b", BadChar),
        ("a*b", BadChar),
        ("a\nb", BadChar),
        ("a\tb", BadChar),
        ("a\u{0}b", BadChar),
        ("a\u{7f}b", BadChar),
        (".", LeadingDot),
        ("..", LeadingDot),
        (".git", LeadingDot),
        ("a.", TrailingSpace),
        ("a ", TrailingSpace),
        ("a\u{85}b", BadChar), // C1 の制御文字
        ("a\u{9f}b", BadChar),
        ("a. ", TrailingSpace),
        ("../x", Separator),
        ("a/../b", Separator),
        ("C:", BadChar),
        ("COM1 .x", Reserved),
        (" ", TrailingSpace),
        ("CON", Reserved),
        ("con", Reserved),
        ("PRN", Reserved),
        ("Aux", Reserved),
        ("NUL", Reserved),
        ("COM1", Reserved),
        ("com9", Reserved),
        ("LPT1", Reserved),
        ("lpt9", Reserved),
        ("CON.txt", Reserved),
        ("nul.x.y", Reserved),
        ("COM3.log", Reserved),
        ("CON .txt", Reserved),
        ("Lpt5.", TrailingSpace),
        ("PRN.", TrailingSpace),
        ("a/", Separator),
        // サーバーの cli_dir_skip が断る名前（一時フォルダ用）
        ("temp", Temporary),
        ("TEMP", Temporary),
        ("Tmp", Temporary),
        ("tmp", Temporary),
        ("fleet-work", Temporary),
        ("Fleet-Work2", Temporary),
        ("fleet-work-x", Temporary),
    ];
    for (name, why) in bad {
        assert_eq!(check_folder_name(name), Err(why), "{name:?}");
    }
    // ホーム（親なし）の直下の AppData は断る（大文字小文字は問わない）・選んだフォルダの下なら端末は見ない（サーバーが断る）
    assert_eq!(check_folder_name_at(true, "AppData"), Err(HomeSettings));
    assert_eq!(check_folder_name_at(true, "appdata"), Err(HomeSettings));
    assert_eq!(check_folder_name_at(true, "AppData2"), Ok(()));
    assert_eq!(check_folder_name_at(false, "AppData"), Ok(()));
    assert_eq!(check_folder_name_at(true, "a/b"), Err(Separator), "名前の決まりが先");
    assert_eq!(check_folder_name_at(false, "temp"), Err(Temporary), "選んだフォルダの下でも一時フォルダ用の名前は断る");
    assert_eq!(FolderNameError::Temporary.to_string(), "その名前は使えません（一時フォルダ用の名前です）");
    // 100 字ちょうどは通り 101 字は断る（UTF-16）
    assert!(check_folder_name(&"a".repeat(100)).is_ok() && check_folder_name(&"a".repeat(101)).is_err());
}

#[test]
fn cli_mkdir_command_line_and_the_climkdir_gate() {
    assert_eq!(cmd_cli_mkdir(None, "新しい").unwrap(), format!("cli mkdir - {}", b64("新しい")), "親なし＝ホーム（-）");
    assert_eq!(cmd_cli_mkdir(Some("C:/Users/x/proj"), "sub").unwrap(), format!("cli mkdir {} {}", b64("C:/Users/x/proj"), b64("sub")));
    let l = cmd_cli_mkdir(Some("D:/加工/段取り表"), "新 しい").unwrap();
    assert_eq!(l.split(' ').count(), 4, "空白は区切りだけ（名前の空白は b64url に入る）: {l}");
    // 名前が決まりの外・親の形の外は送らない
    for bad in ["", "a/b", "..", "CON", "a ", "a:b"] {
        assert_eq!(cmd_cli_mkdir(None, bad), Err(CmdError::BadName), "{bad:?}");
    }
    assert_eq!(cmd_cli_mkdir(None, "AppData"), Err(CmdError::BadName), "ホーム直下の AppData");
    assert_eq!(cmd_cli_mkdir(None, "temp"), Err(CmdError::BadName), "一時フォルダ用の名前");
    assert_eq!(cmd_cli_mkdir(Some("C:/w"), "Fleet-Work1"), Err(CmdError::BadName), "選んだフォルダの下でも");
    assert_eq!(cmd_cli_mkdir(None, "appdata"), Err(CmdError::BadName));
    assert!(cmd_cli_mkdir(Some("C:/w"), "AppData").is_ok(), "選んだフォルダの下は受け口が決める");
    assert_eq!(cmd_cli_mkdir(Some(""), "a"), Err(CmdError::Empty));
    assert_eq!(cmd_cli_mkdir(Some("C:/w\n"), "a"), Err(CmdError::Control));
    assert_eq!(cmd_cli_mkdir(Some(&"a".repeat(401)), "a"), Err(CmdError::TooLong));
    // climkdir を言うサーバーにだけ（言わないサーバーは知らない命令で接続ごと切る）
    let new = caps("conv convsay clilive climkdir");
    assert!(new.can_cli_mkdir() && new.allows(&cmd_cli_mkdir(None, "a").unwrap()));
    assert!(!new.allows("cli mkdir -") && !new.allows("cli mkdir - a b"), "欄の数が違う");
    let old = caps("conv convsay clilive");
    assert!(!old.can_cli_mkdir() && !old.allows(&cmd_cli_mkdir(None, "a").unwrap()));
    assert!(!caps("conv climkdir").can_cli_mkdir(), "CLI の会話の無い受け口");
    assert!(old.allows("cli dirs"), "ほかの cli の命令は今まで通り");
}

#[test]
fn cli_mkdird_line_parses() {
    let p = b64("C:/Users/x/proj/新しい");
    for w in ["ok", "exists"] {
        assert_eq!(msg(&format!("cli mkdird {w} {p}")), Some(Msg::CliMkdird { result: w.into(), path: Some("C:/Users/x/proj/新しい".into()) }), "{w}");
    }
    for w in ["bad", "noparent", "fail", "taken"] {
        assert_eq!(msg(&format!("cli mkdird {w} -")), Some(Msg::CliMkdird { result: w.into(), path: None }), "{w}");
    }
    assert!(matches!(msg("cli mkdird later -"), Some(Msg::CliMkdird { ref result, path: None }) if result == "later"), "知らない語も読む（画面が一般の訳にする）");
    // 形の違う行は捨てる
    for bad in [
        "cli mkdird ok -".to_string(),              // ok なのに道が無い
        "cli mkdird exists -".to_string(),
        format!("cli mkdird bad {p}"),              // 失敗なのに道が付く
        "cli mkdird ok".to_string(),                // 欄が足りない
        format!("cli mkdird ok {p} x"),             // 欄が多い
        "cli mkdird OK -".to_string(),              // 語の形
        "cli mkdird ok a+b".to_string(),            // base64url でない
        "cli mkdird ok .".to_string(),              // 空の道
        format!("cli mkdird ok {}", b64("C:/w\nx")), // 制御の字
        "cli mkdird".to_string(),
    ] {
        assert_eq!(msg(&bad), None, "{bad}");
    }
}

// ---------------------------------------------------------------- 会話どうしの転送（caps xfwd・cfwd・cfwdd）

#[test]
fn cfwd_shapes_and_limits() {
    assert_eq!(cmd_cfwd(LID_A, LID_B, "続けて").unwrap(), format!("cfwd {LID_A} {LID_B} {}", b64("続けて")));
    // 改行は通る・行の中の空白の区切りは増えない
    assert_eq!(cmd_cfwd(LID_A, LID_B, "1 行目\n2 行目").unwrap().split(' ').count(), 4);
    // 空は送れない（csay の `.` は無い）
    assert_eq!(cmd_cfwd(LID_A, LID_B, ""), Err(CmdError::Empty));
    // csay と同じ字数（UTF-16 で 1000）・制御の字
    assert!(cmd_cfwd(LID_A, LID_B, &"あ".repeat(1000)).is_ok());
    assert_eq!(cmd_cfwd(LID_A, LID_B, &"あ".repeat(1001)), Err(CmdError::TooLong));
    assert!(cmd_cfwd(LID_A, LID_B, &"😀".repeat(500)).is_ok());
    assert_eq!(cmd_cfwd(LID_A, LID_B, &"😀".repeat(501)), Err(CmdError::TooLong));
    for bad in ["a\u{0}b", "a\tb", "a\rb", "a\u{7f}"] {
        assert_eq!(cmd_cfwd(LID_A, LID_B, bad), Err(CmdError::Control), "{bad:?}");
    }
    // 番号の形は送り元・送り先の両方を見る
    assert_eq!(cmd_cfwd("local_zz", LID_B, "x"), Err(CmdError::BadId));
    assert_eq!(cmd_cfwd(LID_A, "local_zz", "x"), Err(CmdError::BadId));
    assert_eq!(cmd_cfwd(LID_A, &LID_B.to_uppercase(), "x"), Err(CmdError::BadId));
    // 同じ会話でも作れる（断るのはサーバー）
    assert!(cmd_cfwd(LID_A, LID_A, "x").is_ok());
}

#[test]
fn xfwd_gate_follows_the_receivers_caps() {
    let line = cmd_cfwd(LID_A, LID_B, "x").unwrap();
    let new = caps("conv convsay xfwd");
    assert!(new.can_xfwd() && new.allows(&line));
    // xfwd の無い（古い）サーバーへは送らない・打てないサーバー（convsay 無し）も同じ
    let old = caps("conv convsay srvq");
    assert!(!old.can_xfwd() && !old.allows(&line));
    assert!(!caps("conv xfwd").can_xfwd() && !caps("conv xfwd").allows(&line), "会話へ打てない受け口");
    assert!(!caps("").allows(&line));
    // 欄の数が違う行は通さない
    assert!(!new.allows(&format!("cfwd {LID_A} {LID_B}")) && !new.allows(&format!("cfwd {LID_A} {LID_B} a b")));
    // ほかの命令は今まで通り
    assert!(old.allows(&format!("csay {LID_A} {}", b64("x"))));
}

#[test]
fn cfwdd_line_parses() {
    for w in ["ok", "queued", "full", "nocan", "same", "denied", "running", "busy", "gone", "later"] {
        assert_eq!(msg(&format!("cfwdd {LID_A} {LID_B} {w}")), Some(Msg::Cfwdd { from: LID_A.into(), to: LID_B.into(), word: w.into() }), "{w}");
    }
    for bad in [
        format!("cfwdd {LID_A} {LID_B}"),          // 欄が足りない
        format!("cfwdd {LID_A} {LID_B} ok x"),     // 欄が多い
        format!("cfwdd local_zz {LID_B} ok"),      // 送り元の番号の形
        format!("cfwdd {LID_A} local_zz ok"),      // 送り先の番号の形
        format!("cfwdd {LID_A} {LID_B} OK"),       // 語の形
        format!("cfwdd {LID_A} {LID_B} {}", "a".repeat(13)),
    ] {
        assert_eq!(msg(&bad), None, "{bad}");
    }
}

// ---------------------------------------------------------------- 入力欄の上の候補（caps sug・sugv・cli sug）

fn sug_of(l: &str) -> Option<(String, i64, Vec<String>)> {
    match msg(l) {
        Some(Msg::CliSug { lid, seq, items, .. }) => Some((lid, seq, items)),
        Some(o) => panic!("{l} -> {o:?}"),
        None => None,
    }
}

#[test]
fn sug_line_reads_one_to_four_picks_and_the_clear_form() {
    let (lid, seq, items) = sug_of(&format!("cli sug {LID_A} 42 pick {},{}", b64("はい"), b64("いいえ"))).unwrap();
    assert_eq!((lid.as_str(), seq, items), (LID_A, 42, vec!["はい".to_owned(), "いいえ".to_owned()]));
    // 1 件・4 件ちょうど・通しは符号つき（前の方は 0 以下もある）
    assert_eq!(sug_of(&format!("cli sug {LID_A} 0 pick {}", b64("A にする"))).unwrap().2, ["A にする"]);
    assert_eq!(sug_of(&format!("cli sug {LID_A} -3 pick {}", b64("1"))).unwrap().1, -3);
    let four = ["a", "b", "c", "d"].map(b64).join(",");
    assert_eq!(sug_of(&format!("cli sug {LID_A} 1 pick {four}")).unwrap().2.len(), SUG_MAX);
    // 消す（空）
    assert_eq!(sug_of(&format!("cli sug {LID_A} 7 - -")), Some((LID_A.to_owned(), 7, vec![])));
    // 40 字ちょうどは読む・前後の空白は落とす・同じ字は 1 つ
    assert_eq!(sug_of(&format!("cli sug {LID_A} 1 pick {}", b64(&"あ".repeat(SUG_CHARS)))).unwrap().2[0].chars().count(), SUG_CHARS);
    assert_eq!(sug_of(&format!("cli sug {LID_A} 1 pick {},{},{}", b64(" はい "), b64("はい"), b64("いいえ"))).unwrap().2, ["はい", "いいえ"]);
}

/// 元が `ai` の行（AI の候補）は ai の印が付く・`pick` と消す行は付かない。
#[test]
fn sug_line_with_ai_marks_the_candidate_as_an_ai_one() {
    let ai_of = |l: &str| match msg(l) {
        Some(Msg::CliSug { ai, .. }) => ai,
        o => panic!("{l} -> {o:?}"),
    };
    assert!(ai_of(&format!("cli sug {LID_A} 9 ai {}", b64("テストを回して"))));
    assert_eq!(sug_of(&format!("cli sug {LID_A} 9 ai {}", b64("  テストを回して "))).unwrap().2, ["テストを回して"], "前後の空白は落とす");
    assert!(!ai_of(&format!("cli sug {LID_A} 9 pick {}", b64("はい"))));
    assert!(!ai_of(&format!("cli sug {LID_A} 9 - -")), "消す行は ai でない");
    let key = [3u8; 32];
    let nonce = "00112233445566778899aabbccddeeff";
    let c = Chan::new("x7pro", key, nonce);
    let body = format!("cli sug {LID_A} 5 ai {}", b64("続けて"));
    let signed = format!("{body} {}", sign_reply(&key, nonce, &body));
    assert_eq!(c.open(&signed), Inbound::Msg(Msg::CliSug { lid: LID_A.into(), seq: 5, items: vec!["続けて".into()], ai: true }));
    assert_eq!(c.open(&signed.replacen(" ai ", " pick ", 1)), Inbound::Forged, "元を書き換えたら印が合わない");
}

#[test]
fn sug_line_with_a_bad_shape_is_dropped_whole() {
    let ng = |l: String| assert_eq!(msg(&l), None, "{l}");
    let five = ["a", "b", "c", "d", "e"].map(b64).join(",");
    ng(format!("cli sug {LID_A} 1 pick {five}")); // 4 件超
    ng(format!("cli sug {LID_A} 1 pick {},{}", b64("はい"), b64(&"あ".repeat(SUG_CHARS + 1)))); // 1 件が 41 字（良い物と混ざっても行ごと捨てる）
    ng(format!("cli sug {LID_A} 1 pick {}", b64("a\nb"))); // 制御の字
    ng(format!("cli sug {LID_A} 1 pick {}", b64("  "))); // 空白だけ
    ng(format!("cli sug {LID_A} 1 pick .")); // 空の候補
    ng(format!("cli sug {LID_A} 1 pick {},", b64("a"))); // 空の欄
    ng(format!("cli sug {LID_A} 1 pick a*b")); // base64url でない
    ng(format!("cli sug {LID_A} 1 pick")); // 欄が足りない
    ng(format!("cli sug {LID_A} 1 pick {} x", b64("a"))); // 欄が多い
    ng(format!("cli sug {LID_A} 1 AI {}", b64("a"))); // 種類は小文字
    ng(format!("cli sug {LID_A} 1 gen {}", b64("a"))); // 知らない種類（段③で足す語）は行ごと捨てる
    ng(format!("cli sug {LID_A} 1 ai {}", b64(&"あ".repeat(SUG_CHARS + 1)))); // ai も 41 字は捨てる
    ng(format!("cli sug {LID_A} 1 ai {}", b64("a\nb"))); // ai も制御の字は捨てる
    ng(format!("cli sug {LID_A} 1 ai -")); // ai の中身が無い
    ng(format!("cli sug {LID_A} 1 ai {} x", b64("a"))); // 欄が多い
    ng(format!("cli sug {LID_A} 1 - {}", b64("a"))); // 消すのに字がある
    ng(format!("cli sug {LID_A} 1 pick -")); // 種類があるのに中身が無い
    ng(format!("cli sug {LID_A} x pick {}", b64("a"))); // 通しが数でない
    ng(format!("cli sug {LID_A} 1234567890123456789 pick {}", b64("a"))); // 通しが 19 桁
    ng(format!("cli sug local_zz 1 pick {}", b64("a"))); // カードの番号の形
    ng(format!("cli sug {} 1 pick {}", LID_A.to_uppercase(), b64("a")));
}

#[test]
fn sug_line_must_be_server_signed_and_sugv_follows_the_caps() {
    // cli draft・cli perm と同じ道: サーバーの印の合う行だけ読む（印の違う偽の行は Forged）
    let key = [3u8; 32];
    let nonce = "00112233445566778899aabbccddeeff";
    let c = Chan::new("x7pro", key, nonce);
    let body = format!("cli sug {LID_A} 5 pick {}", b64("はい"));
    let signed = format!("{body} {}", sign_reply(&key, nonce, &body));
    assert_eq!(c.open(&signed), Inbound::Msg(Msg::CliSug { lid: LID_A.into(), seq: 5, items: vec!["はい".into()], ai: false }));
    let forged = format!("{body} {}", sign_reply(&[9u8; 32], nonce, &body));
    assert_eq!(c.open(&forged), Inbound::Forged, "別の鍵の印");
    assert_eq!(c.open(&signed.replacen(" 5 pick", " 6 pick", 1)), Inbound::Forged, "本文（通し）を書き換えた");
    let other = format!("{body} {}", sign_reply(&key, "ffeeddccbbaa99887766554433221100", &body));
    assert_eq!(c.open(&other), Inbound::Forged, "別の接続の印");
    assert_eq!(c.open(&body), Inbound::Forged, "印が無い");
    // sugv: caps `sug` を言うサーバーだけ・会話のパネルが要る・形は sugv 0|1
    let new = caps("conv convsay sug");
    assert!(new.can_sug() && new.allows(&cmd_sugv(true)) && new.allows(&cmd_sugv(false)));
    assert_eq!((cmd_sugv(true).as_str(), cmd_sugv(false).as_str()), ("sugv 1", "sugv 0"));
    let old = caps("conv convsay mwatch side");
    assert!(!old.can_sug() && !old.allows("sugv 1") && !old.allows("sugv 0"), "sug を言わない受け口へは送らない");
    assert!(!caps("sug").can_sug() && !caps("sug").allows("sugv 1"), "会話の板が無い");
    assert!(!caps("").allows("sugv 1"), "caps が来る前は何も言わない");
    assert!(!new.allows("sugv 2") && !new.allows("sugv") && !new.allows("sugv 1 1") && !new.allows("sugv x"), "形の違う sugv は送らない");
    // 古い命令の関所は変わらない
    assert!(old.allows("watch -") && old.allows("side 1"));
}

// ---------------------------------------------------------------- 候補が出ない訳（caps sugw・sugv 2・cli sgw）

/// 約束の語（サーバー `SUG_WHY_WORDS` と同じ並び）。
const WHY_WORDS: [&str; 15] = ["agy", "out", "noplan", "nocli", "login", "old", "unsafe", "shell", "paused", "retry", "quota", "cver", "nostop", "dead", "missed"];

fn why_of(l: &str) -> Option<(String, i64, Option<String>)> {
    match msg(l) {
        Some(Msg::CliSugWhy { lid, seq, word }) => Some((lid, seq, word)),
        Some(o) => panic!("{l} -> {o:?}"),
        None => None,
    }
}

#[test]
fn sgw_line_reads_one_word_or_the_clear_form_and_drops_a_bad_shape_whole() {
    assert_eq!(why_of(&format!("cli sgw {LID_A} 7 agy")), Some((LID_A.to_owned(), 7, Some("agy".to_owned()))));
    assert_eq!(why_of(&format!("cli sgw {LID_A} 7 -")), Some((LID_A.to_owned(), 7, None)), "消す");
    for w in WHY_WORDS {
        assert_eq!(why_of(&format!("cli sgw {LID_A} 7 {w}")).unwrap().2.as_deref(), Some(w));
    }
    for bad in [
        format!("cli sgw {LID_A}"),                       // 欄が足りない
        format!("cli sgw {LID_A} 7"),                     // 語が無い
        format!("cli sgw {LID_A} agy"),                   // 通しが無い（前の形）
        format!("cli sgw {LID_A} 7 agy x"),               // 欄が多い
        format!("cli sgw {LID_A} x agy"),                 // 通しが数でない
        format!("cli sgw {LID_A} 1234567890123456789 agy"), // 通しが 19 桁
        format!("cli sgw {LID_A} 7 AGY"),                 // 大文字
        format!("cli sgw {LID_A} 7 a1"),                  // 数字
        format!("cli sgw {LID_A} 7 ag-y"),                // 記号
        format!("cli sgw {LID_A} 7 {}", "a".repeat(17)),  // 17 字
        format!("cli sgw {LID_A} 7 "),                    // 空の語
        "cli sgw local_zz 7 agy".to_string(),             // カードの番号の形
        format!("cli sgw {} 7 agy", LID_A.to_uppercase()),
        format!("cli sug {LID_A} 7 agy"),                 // 候補の行の形ではない
    ] {
        assert!(!matches!(msg(&bad), Some(Msg::CliSugWhy { .. })), "{bad}");
    }
    assert!(why_of(&format!("cli sgw {LID_A} 7 {}", "a".repeat(16))).is_some(), "16 字ちょうどは読む（知らない語は画面が出さない）");
}

#[test]
fn every_promised_word_has_a_short_plain_sentence_and_unknown_words_have_none() {
    for w in WHY_WORDS {
        let t = sug_why_text(w).unwrap_or_else(|| panic!("文が無い語 {w}"));
        assert!(!t.is_empty() && t.chars().count() <= 60, "{w}: {t}");
        assert_eq!(sug_why_full(w), Some(format!("{}：{t}", sug_why_head())));
        for bad in ["気づき", "札", "受け口", "見張り", "釦", "板"] {
            assert!(!t.contains(bad), "造語を出さない {w}: {bad}");
        }
    }
    assert_eq!((sug_why_text("zzz"), sug_why_full("")), (None, None));
    assert_eq!(sug_why_head(), "この会話では AI の候補は出ません");
    assert_eq!(sug_why_text("agy"), Some("Antigravity の利用の許可がありません（設定で有効にできます）"));
    assert_eq!((sug_why_text("off"), sug_why_text("own")), (None, None), "自分で選んだ設定（off・own）は受け口が訳にしない＝文も無い");
    assert_eq!(sug_why_text("login"), Some("ログインが切れています"));
    assert_eq!(sug_why_text("quota"), Some("使用回数の上限に達しました（1 時間後に再開）"));
    assert_eq!(sug_why_text("noplan"), Some("この AI はツールを止める設定が確かめられないため、対象外です"));
}

#[test]
fn sgw_line_must_be_server_signed_and_sugv_two_follows_the_caps() {
    let key = [3u8; 32];
    let nonce = "00112233445566778899aabbccddeeff";
    let c = Chan::new("x7pro", key, nonce);
    let body = format!("cli sgw {LID_A} 7 agy");
    let signed = format!("{body} {}", sign_reply(&key, nonce, &body));
    assert_eq!(c.open(&signed), Inbound::Msg(Msg::CliSugWhy { lid: LID_A.into(), seq: 7, word: Some("agy".into()) }));
    assert_eq!(c.open(&signed.replacen(" agy ", " off ", 1)), Inbound::Forged, "語を書き換えたら印が合わない");
    assert_eq!(c.open(&signed.replacen(" 7 ", " 8 ", 1)), Inbound::Forged, "通しを書き換えたら印が合わない");
    assert_eq!(c.open(&body), Inbound::Forged, "印が無い");
    // sugv 2 は caps に sug と sugw の両方を言うサーバーだけ（言わないサーバーは知らない値で接続ごと切る）
    let new = caps("conv convsay sug sugw");
    assert!(new.can_sug_why() && new.can_sug());
    assert!(new.allows("sugv 2") && new.allows("sugv 1") && new.allows("sugv 0"));
    let plain = caps("conv convsay sug");
    assert!(plain.can_sug() && !plain.can_sug_why());
    assert!(!plain.allows("sugv 2") && plain.allows("sugv 1") && plain.allows("sugv 0"), "sugw を言わない受け口へ 2 は送らない");
    assert!(!caps("conv convsay sugw").can_sug_why(), "sug が無ければ偽");
    assert!(!caps("sug sugw").can_sug_why(), "会話の板が無ければ偽");
    assert!(!new.allows("sugv 3") && !new.allows("sugv 22") && !new.allows("sugv 2 2") && !new.allows("sugv"), "形の違う sugv は送らない");
    assert_eq!((cmd_sugv_level(2).as_str(), cmd_sugv_level(1).as_str(), cmd_sugv_level(0).as_str(), cmd_sugv_level(9).as_str()), ("sugv 2", "sugv 1", "sugv 0", "sugv 0"));
    assert_eq!((cmd_sugv(true).as_str(), cmd_sugv(false).as_str()), ("sugv 1", "sugv 0"), "今までの関数は変わらない");
}

#[test]
fn can_word_sug_is_read_after_files() {
    assert!(can_of(&format!("can {LID_A} send,files,sug")).unwrap().1.sug);
    assert!(!can_of(&format!("can {LID_A} send,files")).unwrap().1.sug, "来なかった語は偽");
    assert_eq!(can_of(&format!("can {LID_A} sug")).unwrap().1, CliCan { sug: true, ..CliCan::default() });
}

/// 問いの字の印（caps `permmark`）は、サーバー・スマホと同じ見本の表のとおり（日本語・絵文字・改行・タブ・省略・覚える規則つき）。
#[test]
fn perm_the_question_mark_matches_the_shared_table() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pc-remote/testdata/perm_mark_table.tsv");
    let table = std::fs::read_to_string(path).expect("見本の表");
    let mut rows = 0;
    for line in table.split('\n').filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (mark, escaped) = line.split_once('\t').expect("印<TAB>問いの字");
        let mut text = String::new();
        let mut chars = escaped.chars();
        while let Some(c) = chars.next() {
            text.push(match c {
                '\\' => match chars.next() {
                    Some('t') => '\t',
                    Some('n') => '\n',
                    Some('r') => '\r',
                    Some('\\') => '\\',
                    other => panic!("知らない逃がし: {other:?}"),
                },
                c => c,
            });
        }
        assert_eq!(text_mark(&text), mark, "{text:?}");
        rows += 1;
    }
    assert!(rows >= 11, "{rows}");
}
