use super::*;

const NONCE: &str = "00112233445566778899aabbccddeeff";
const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const LID_B: &str = "local_0000000b-0000-4000-8000-00000000000b";

fn key() -> Key {
    let mut k = [0u8; 32];
    for (i, b) in k.iter_mut().enumerate() {
        *b = i as u8;
    }
    k
}

fn b64(s: &str) -> String {
    if s.is_empty() { ".".to_string() } else { URL_SAFE_NO_PAD.encode(s.as_bytes()) }
}

/// サーバーの返事の行を作る（サーバーの `"%s %s" % (body, sign_reply(...))` と同じ）。
fn reply(body: &str) -> String {
    format!("{body} {}", sign_reply(&key(), NONCE, body))
}

// ---- 印（スマホの CoreTest・サーバーの test_pc_remote.py の VECTOR_* と同じ値）

#[test]
fn line_sign_matches_phone_vector() {
    assert_eq!(sign(&key(), NONCE, "x7pro 1 1700000000000 move 3 -4"), "86ce89eb535c30cd5164c65f503fb58900a255d7a84b982c45e72ac8d66289bc");
}

#[test]
fn reply_sign_matches_phone_vector() {
    assert_eq!(sign_reply(&key(), NONCE, "ok 1"), "68c2639fac63893584f70cdb01e0f43eb513ab3346e56f43e0fe0ec9c4751c61");
}

#[test]
fn chan_line_shape_seq_and_time() {
    let mut c = Chan::new("x7pro", key(), NONCE);
    assert_eq!(c.seq(), 0);
    let l1 = c.line("move 3 -4", 1_700_000_000_000);
    assert_eq!(l1, "x7pro 1 1700000000000 move 3 -4 86ce89eb535c30cd5164c65f503fb58900a255d7a84b982c45e72ac8d66289bc", "電話の見本と同じ行");
    let l2 = c.line("ping", 1_700_000_001_500);
    let p: Vec<&str> = l2.split(' ').collect();
    assert_eq!(&p[..4], ["x7pro", "2", "1700000001500", "ping"], "通し番号は1つずつ・時刻は渡した値");
    assert_eq!(p[4], sign(&key(), NONCE, "x7pro 2 1700000001500 ping"));
    assert_eq!(c.line("ping", 1).split(' ').nth(1), Some("3"));
    assert_eq!(c.seq(), 3);
    // 新しい接続は 1 から
    assert_eq!(Chan::new("x7pro", key(), NONCE).line("ping", 5).split(' ').nth(1), Some("1"));
}

#[test]
fn open_accepts_only_server_signed_lines() {
    let c = Chan::new("x7pro", key(), NONCE);
    assert_eq!(c.open(&reply("ok 7")), Inbound::Msg(Msg::Ok(7)));
    assert_eq!(c.open(&reply("released")), Inbound::Msg(Msg::Released));
    // 印の違う返事は捨てる（別の鍵で作った偽のサーバー）
    let forged = format!("ok 1 {}", sign_reply(&[9u8; 32], NONCE, "ok 1"));
    assert_eq!(c.open(&forged), Inbound::Forged);
    // 別の接続（別の合言葉）の印
    let other = format!("ok 1 {}", sign_reply(&key(), "ffeeddccbbaa99887766554433221100", "ok 1"));
    assert_eq!(c.open(&other), Inbound::Forged);
    // 本文を書き換えた
    let good = reply("ok 1");
    assert_eq!(c.open(&good.replacen("ok 1", "ok 2", 1)), Inbound::Forged);
    // 印が無い
    assert_eq!(c.open("ok 1"), Inbound::Forged);
    assert_eq!(c.open("ok 1 zz"), Inbound::Forged);
    assert_eq!(c.open(""), Inbound::Forged);
    // こちらの行の印（"S" の無い）を返事として返されても通さない
    let req = format!("ok 1 {}", sign(&key(), NONCE, "ok 1"));
    assert_eq!(c.open(&req), Inbound::Forged, "行の印と返事の印は取り違えない");
    // 大文字の16進はサーバーの形ではない
    let (body, mac) = good.split_once(' ').map(|_| good.rsplit_once(' ').unwrap()).unwrap();
    assert_eq!(c.open(&format!("{body} {}", mac.to_uppercase())), Inbound::Forged);
}

#[test]
fn open_ng_and_unknown() {
    let c = Chan::new("x7pro", key(), NONCE);
    assert_eq!(c.open("ng key"), Inbound::Ng("key".into()));
    assert_eq!(c.open("ng time"), Inbound::Ng("time".into()));
    assert_eq!(c.open("ng"), Inbound::Ng(String::new()));
    assert_eq!(c.open("ngx"), Inbound::Forged, "ng の前方一致は通さない");
    // 印の合った知らない行は読み飛ばす（これから足される種類）
    assert_eq!(c.open(&reply("futurething 1 2 3")), Inbound::Skip);
    // 印の合った形の違う行も読み飛ばす
    assert_eq!(c.open(&reply("sessions zzz")), Inbound::Skip);
}

#[test]
fn key_and_names() {
    let k = parse_key(&hex(&key())).unwrap();
    assert_eq!(k, key());
    assert!(parse_key("abc").is_none());
    assert!(parse_key(&format!("g{}", &hex(&key())[1..])).is_none());
    assert!(valid_dev("x7pro") && valid_dev("a-b_c") && valid_dev("0abc"));
    assert!(!valid_dev("X7") && !valid_dev("") && !valid_dev("a b") && !valid_dev("-a") && !valid_dev(&"a".repeat(33)));
    assert!(valid_nonce(NONCE) && !valid_nonce("abc") && !valid_nonce(&NONCE.to_uppercase()));
}

// ---- 読み

#[test]
fn caps_host_addrs() {
    assert_eq!(parse("caps wheelf mod conv notify"), Some(Msg::Caps(Caps(vec!["wheelf".into(), "mod".into(), "conv".into(), "notify".into()]))));
    let Some(Msg::Caps(c)) = parse("caps conv usage") else { panic!() };
    assert!(c.has("conv") && !c.has("notify"));

    assert_eq!(parse(&format!("host pc-alpha-1 {}", b64("開発"))), Some(Msg::Host { id: "pc-alpha-1".into(), label: Some("開発".into()) }));
    // 名前が形に合わなければ名前だけ捨てる・id が形に合わなければ行ごと捨てる
    assert_eq!(parse(&format!("host bravo {}", b64("長すぎる名前です"))), Some(Msg::Host { id: "bravo".into(), label: None }));
    assert_eq!(parse(&format!("host main {}", b64("開発"))), None);
    assert_eq!(parse(&format!("host Upper {}", b64("開発"))), None);
    assert_eq!(parse("host bravo"), None);

    // 私的な住所と Tailscale の帯だけ（外の住所・種類違いは捨てる）
    let Some(Msg::Addrs(a)) = parse("addrs wifi=10.0.41.25 wifi=8.8.8.8 ts=100.64.0.14 ts=10.0.41.9 wifi=10.0.41.25 junk") else { panic!() };
    assert_eq!(
        a,
        vec![Cand { kind: CandKind::Lan, ip: "10.0.41.25".parse().unwrap() }, Cand { kind: CandKind::Ts, ip: "100.64.0.14".parse().unwrap() }]
    );
    assert_eq!(parse("addrs wifi=8.8.8.8"), None, "使える住所が1つも無ければ捨てる");
    assert!(is_tailnet("100.64.0.1".parse().unwrap()) && is_tailnet("100.127.255.255".parse().unwrap()));
    assert!(!is_tailnet("100.63.0.1".parse().unwrap()) && !is_tailnet("100.128.0.1".parse().unwrap()));
}

#[test]
fn sessions_five_and_six_fields() {
    // 6 欄（sessions 4 以上）: lid,名前,最後 ms,印,返事のカード,担当
    let l = format!(
        "sessions {LID_A},{},1700000000000,sr,12,claude {LID_B},{},1699999999999,o,-,codex {},{},5,al,-,claude",
        b64("会話A ❓"),
        b64("Codex の会話"),
        "local_0000000c-0000-4000-8000-00000000000c",
        b64("CLI"),
    );
    let Some(Msg::Sessions(s)) = parse(&l) else { panic!("読めない: {l}") };
    assert_eq!(s.len(), 3);
    assert_eq!(s[0].lid, LID_A);
    assert_eq!(s[0].title, "会話A ❓");
    assert!(s[0].asks() && s[0].starred && s[0].recent && !s[0].agent);
    assert_eq!((s[0].last, s[0].rid, s[0].src.as_str()), (1_700_000_000_000, Some(12), "claude"));
    assert!(s[1].ro && s[1].rid.is_none() && s[1].src == "codex");
    // 印 l は CLI の会話（live は l だけで読む＝a が一緒でも、l だけでも同じ）
    assert!(s[2].live && s[2].agent);
    let l_only = format!("sessions {LID_A},{},5,rl,-,gemini {LID_B},{},6,ra,-,claude", b64("l だけ"), b64("a だけ"));
    let Some(Msg::Sessions(s)) = parse(&l_only) else { panic!("読めない: {l_only}") };
    assert!(s[0].live && !s[0].agent, "l だけでも live（a は無い）");
    assert!(!s[1].live && s[1].agent, "a だけでは live でない");

    // 印 b（サーバー・`clisay 1` を言った接続の、待機中の CLI の会話）: 印の並びの最後・o は消えない
    let lid_c = "local_0000000c-0000-4000-8000-00000000000c";
    let lb = format!("sessions {LID_A},{},5,ob,-,claude {LID_B},{},6,o,-,claude {lid_c},{},7,rob,-,claude", b64("待機"), b64("閲覧のみ"), b64("最近"));
    let Some(Msg::Sessions(s)) = parse(&lb) else { panic!("読めない: {lb}") };
    assert!(s[0].ro && s[0].say && s[1].ro && !s[1].say && s[2].ro && s[2].say && s[2].recent);
    assert!(!s[2].live && !s[2].agent, "b は l・a と別の印");
    // 印の順の外（b が o より前）は今まで通り捨てる
    assert_eq!(parse(&format!("sessions {LID_A},{},5,bo,-,claude", b64("順違い"))), None);

    // 自動で再起動はカードの印ではなく `ka` の行で決める＝一覧の印に k は無い
    assert_eq!(parse(&format!("sessions {LID_A},{},5,olbk,-,claude", b64("k は印でない"))), None);

    // 5 欄の古い形
    let l5 = format!("sessions {LID_A},{},5,s,-", b64("古い形"));
    let Some(Msg::Sessions(s)) = parse(&l5) else { panic!() };
    assert_eq!((s[0].title.as_str(), s[0].starred, s[0].src.as_str(), s[0].ro), ("古い形", true, "claude", false));

    // 無い
    assert_eq!(parse("sessions -"), Some(Msg::Sessions(vec![])));
    assert_eq!(parse("sessions"), None);
}

#[test]
fn sessions_rejects_bad_shapes() {
    let t = b64("x");
    for bad in [
        format!("sessions local_zz,{t},5,-,-,claude"),                  // カードの番号の形
        format!("sessions {LID_A},{t},5x,-,-,claude"),                  // 時刻が数でない
        format!("sessions {LID_A},{t},5,xyz,-,claude"),                 // 知らない印
        format!("sessions {LID_A},{t},5,rs,-,claude"),                  // 印の順が違う
        format!("sessions {LID_A},{t},5,-,x,claude"),                   // 返事のカードが数でない
        format!("sessions {LID_A},{t},5,-,-,Claude"),                   // 担当の形
        format!("sessions {LID_A},{t},5,-"),                            // 欄が足りない
        format!("sessions {LID_A},***,5,-,-,claude"),                   // 名前が base64url でない
        format!("sessions {LID_A},{t},5,-,-,claude {LID_B},{t},5,-,-"), // 欄の数が混ざる
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
    // 5 欄は 24 本まで・6 欄は 300 本まで（サーバーの 64 本＋`proj 1` を言った接続だけが受ける「入れた会話」200 本に余裕）
    let row5 = format!("{LID_A},{t},5,-,-");
    let row6 = format!("{LID_A},{t},5,-,-,claude");
    assert!(parse(&format!("sessions {}", vec![row5.as_str(); 24].join(" "))).is_some());
    assert!(parse(&format!("sessions {}", vec![row5.as_str(); 25].join(" "))).is_none());
    assert!(parse(&format!("sessions {}", vec![row6.as_str(); 264].join(" "))).is_some());
    assert!(parse(&format!("sessions {}", vec![row6.as_str(); 300].join(" "))).is_some());
    assert!(parse(&format!("sessions {}", vec![row6.as_str(); 301].join(" "))).is_none());
}

#[test]
fn conv_blocks_and_state() {
    assert_eq!(parse(&format!("conv {LID_A} 3 start")), Some(Msg::ConvStart { lid: LID_A.into(), epoch: 3 }));
    assert_eq!(parse(&format!("conv {LID_A} x start")), None);
    assert_eq!(parse(&format!("conv {LID_A} 3 begin")), None);

    let m = parse(&format!("cb 3 7 u 1700000000000 {}", b64("こんにちは\n2行目")));
    assert_eq!(m, Some(Msg::Block(Block { epoch: 3, seq: 7, kind: BlockKind::User, ms: 1_700_000_000_000, text: "こんにちは\n2行目".into() })));
    for (k, want) in [("a", BlockKind::Assistant), ("t", BlockKind::Tool), ("n", BlockKind::Notice)] {
        let Some(Msg::Block(b)) = parse(&format!("cb 1 1 {k} 5 {}", b64("x"))) else { panic!() };
        assert_eq!(b.kind, want);
    }
    assert_eq!(parse(&format!("cb 1 1 z 5 {}", b64("x"))), None, "知らない種類");
    assert_eq!(parse("cb 1 1 u 5 ***"), None);
    assert!(matches!(parse("cb 1 1 u 5 ."), Some(Msg::Block(b)) if b.text.is_empty()), ". は空");
    assert_eq!(parse("cb 1234567890 1 u 5 ."), None, "番は9桁まで");

    for (w, s) in [("busy", ConvState::Busy), ("idle", ConvState::Idle), ("bad", ConvState::Bad), ("gone", ConvState::Gone)] {
        assert_eq!(parse(&format!("cs 4 {w}")), Some(Msg::ConvState { epoch: 4, state: s }));
    }
    assert_eq!(parse("cs 4 thinking"), None);
    assert_eq!(parse(&format!("fronted {LID_A} ok")), Some(Msg::Fronted { lid: LID_A.into(), word: "ok".into() }));
    assert_eq!(parse(&format!("fronted {LID_A} OK")), None);
}

#[test]
fn block_tool_helpers() {
    let b = Block { epoch: 1, seq: 1, kind: BlockKind::Tool, ms: 0, text: "Edit\tfoo.rs を直す\n+新しい行\n-古い行\n \n⋯ 大きい直し".into() };
    assert_eq!(b.tool_name(), "Edit");
    assert_eq!(b.tool_desc(), "foo.rs を直す");
    assert_eq!(b.diff(), vec!["+新しい行", "-古い行", " ", "⋯ 大きい直し"]);
    let plain = Block { epoch: 1, seq: 1, kind: BlockKind::Tool, ms: 0, text: "Bash".into() };
    assert_eq!((plain.tool_name(), plain.tool_desc(), plain.diff().len()), ("Bash", "", 0));
}

#[test]
fn usage_lines() {
    assert_eq!(parse("usage -"), Some(Msg::Usage(Usage { at: 0, src: '-', wins: vec![] })));
    let l = format!("usage 1700000000000 p {},89,1700100000000 {},12.5,-", b64("5-hour limit"), b64("Weekly · all models"));
    let Some(Msg::Usage(u)) = parse(&l) else { panic!("{l}") };
    assert_eq!((u.at, u.src), (1_700_000_000_000, 'p'));
    assert_eq!(u.wins.len(), 2);
    assert_eq!((u.wins[0].label.as_str(), u.wins[0].pct, u.wins[0].reset), ("5-hour limit", 89.0, Some(1_700_100_000_000)));
    assert_eq!((u.wins[1].pct, u.wins[1].reset), (12.5, None));
    // 形の違い
    for bad in [
        "usage 1 x aaa,1,-".to_string(),           // 元の字
        format!("usage 1 p {},1", b64("a")),       // 欄が足りない
        format!("usage 1 p {},abc,-", b64("a")),   // 百分率
        format!("usage 1 p {},12345,-", b64("a")), // 桁
        "usage 1 p .,1,-".to_string(),             // 名前が空
        format!("usage x p {},1,-", b64("a")),     // 時刻
    ] {
        assert_eq!(parse(&bad), None, "{bad}");
    }
    // usage2: 3 群（: でつなぐ・- は読めない群）
    let g = format!("1700000000000:p:{},5,-", b64("週"));
    let Some(Msg::Usage2(gs)) = parse(&format!("usage2 {g} - -")) else { panic!() };
    assert_eq!(gs.len(), 3);
    assert_eq!((gs[0].at, gs[0].wins.len()), (1_700_000_000_000, 1));
    assert_eq!((gs[1].at, gs[2].wins.len()), (0, 0));
    assert_eq!(parse("usage2 - -"), None);
}

#[test]
fn notes() {
    let t = b64("会話\tの名前");
    let m = parse(&format!("nt abc:1 perm {LID_A} {t} 1700000000000"));
    assert_eq!(
        m,
        Some(Msg::Note(Note::Shown {
            id: "abc:1".into(),
            kind: NoteKind::Perm,
            lid: Some(LID_A.into()),
            title: "会話 の名前".into(),
            since: 1_700_000_000_000
        })),
        "制御の字は空白に"
    );
    let Some(Msg::Note(Note::Shown { lid, kind, .. })) = parse(&format!("nt x login - {t} 5")) else { panic!() };
    assert_eq!((lid, kind), (None, NoteKind::Login));
    for (k, want) in [("ask", NoteKind::Ask), ("stop", NoteKind::Stop)] {
        assert!(matches!(parse(&format!("nt x {k} - {t} 5")), Some(Msg::Note(Note::Shown { kind, .. })) if kind == want));
    }
    assert_eq!(parse("nx abc:1"), Some(Msg::Note(Note::Gone { id: "abc:1".into() })));
    assert_eq!(parse("ne"), Some(Msg::Note(Note::End)));
    // 形の違い
    assert_eq!(parse(&format!("nt x bogus - {t} 5")), None);
    assert_eq!(parse(&format!("nt X perm - {t} 5")), None, "id は小文字");
    assert_eq!(parse(&format!("nt x perm - {t}")), None);
    assert_eq!(parse("nx"), None);
    assert_eq!(parse("ne 1"), None);
    // 題は 60 字まで
    let long = "あ".repeat(100);
    let Some(Msg::Note(Note::Shown { title, .. })) = parse(&format!("nt x ask - {} 5", b64(&long))) else { panic!() };
    assert_eq!(title.chars().count(), 60);
}

#[test]
fn commands() {
    assert_eq!(cmd_sessions(10), "sessions 10");
    assert_eq!(cmd_sessions(0), "sessions 0");
    assert_eq!(cmd_watch(Some(LID_A)).unwrap(), format!("watch {LID_A}"));
    assert_eq!(cmd_watch(None).unwrap(), "watch -");
    assert_eq!(cmd_front(LID_A).unwrap(), format!("front {LID_A}"));
}

/// M8: watch・front は会話のカードの番号を確かめる（形の違う行を作らない）。
#[test]
fn watch_and_front_check_the_lid() {
    for bad in ["", "x", "local_1", "local_0000000a-0000-4000-8000-00000000000a\n", "local_0000000A-0000-4000-8000-00000000000a", "local_0000000a-0000-4000-8000-00000000000a x"] {
        assert_eq!(cmd_watch(Some(bad)), Err(CmdError::BadId), "{bad:?}");
        assert_eq!(cmd_front(bad), Err(CmdError::BadId), "{bad:?}");
    }
}

#[test]
fn unb64_forms() {
    assert_eq!(unb64("."), Some(String::new()));
    assert_eq!(unb64(""), None);
    assert_eq!(unb64("44GC8J-YgA"), Some("あ😀".into()), "電話の text の見本");
    assert_eq!(unb64("a=="), None, "= は付かない");
    assert_eq!(unb64("a+b/"), None, "標準の base64 の字は通さない");
}
