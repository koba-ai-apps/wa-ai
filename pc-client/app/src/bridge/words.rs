//! サーバーの「訳の語」（csaid・cli did・cli newed・answer・said）→ 画面の下のバーに出す字（スマホの Conv.sayNote・Reply.say と同じ言い方）。
//! 字は `pc_core::i18n` の表（キー `words.*`）から今の言葉で引く（英語切り替え）。
use pc_core::i18n::{t, tf};


/// 知らない語（サーバーが新しい等）の失敗の訳の控え（見える字 → 原因の語）。新しい物が後ろ・8 件まで。
static UNKNOWN_CODES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// 見える字に結びつけて、原因の語を控える（`unk`・`unk_note`）。
fn remember_code(visible: &str, w: &str) {
    if let Ok(mut v) = UNKNOWN_CODES.lock() {
        v.retain(|(a, _)| a != visible);
        v.push((visible.to_owned(), w.to_owned()));
        if v.len() > 8 {
            v.remove(0);
        }
    }
}

/// 知らない語の失敗の訳: 見える字は「原因が分かりませんでした」で、語は乗せた時の説明だけに出す（`code_of`）。
pub fn unk(key: &'static str, w: &str) -> String {
    let visible = t(key).to_owned();
    remember_code(&visible, w);
    visible
}

/// `unk` が返した字に結びつけた原因の語（乗せた時の説明用）。
pub fn code_of(visible: &str) -> Option<String> {
    UNKNOWN_CODES.lock().ok().and_then(|v| v.iter().rev().find(|(a, _)| a == visible).map(|(_, c)| c.clone()))
}

/// 送った結果の帯の字。`(字, 成功か)`。
pub type Note = (String, bool);

/// サーバーの語 `pcterm`（その Claude の裏の会話を PC のターミナルで開いている間は Wa-Ai から送らない）の字（スマホの Conv と同じ言い方）。
pub fn pcterm() -> &'static str {
    t("words.pcterm")
}

/// csay の訳（csaid）。`head` は灰色の候補を送れた時の先頭。
pub fn csaid(word: &str, empty: bool, head: Option<&str>) -> Note {
    let ok = word == "ok" || word == "later" || word == "queued";
    let s = match word {
        "ok" if empty => match head {
            Some(h) if !h.is_empty() => tf("words.csay_gray_head", &[("h", &(h).to_string())]),
            _ => t("words.csay_gray").to_owned(),
        },
        "ok" => t("words.csay_ok").to_owned(),
        // 考え中の CLI の会話の文をサーバーが預かった（番の終わりに送る）
        "later" => t("words.csay_later").to_owned(),
        // サーバーの預かり（caps srvq）: 作業中の文をサーバーが預かった（区切りで送る＝PC 版を閉じても送られる）・その会話の預かりがいっぱい
        "queued" => t("words.csay_queued").to_owned(),
        "full" => t("words.csay_full").to_owned(),
        "gone" => t("words.csay_gone").to_owned(),
        "ro" => t("words.csay_ro").to_owned(),
        "noadd" => t("words.csay_noadd").to_owned(),
        "noq" => t("words.csay_noq").to_owned(),
        "nosession" => t("words.csay_nosession").to_owned(),
        // PC の Claude のアプリが 2 画面で、その会話の画面を見分けられない（打っていない）
        "split" => t("words.csay_split").to_owned(),
        // PC の Claude のアプリのウィンドウが見つからない
        "nowin" => t("words.csay_nowin").to_owned(),
        "running" => t("words.csay_running").to_owned(),
        "busy" => t("words.csay_busy").to_owned(),
        "unsafe" => t("words.csay_unsafe").to_owned(),
        "nohint" => t("words.csay_nohint").to_owned(),
        "stop" => t("words.csay_stop").to_owned(),
        "wait" => t("words.csay_wait").to_owned(),
        "nosent" => t("words.csay_nosent").to_owned(),
        "error" => t("words.csay_error").to_owned(),
        // 読むだけだった Codex の会話をサーバーの Codex CLI で続ける時の訳
        "inuse" => t("words.csay_inuse").to_owned(),
        // Antigravity の会話を借りて送れなかった訳（どれも送っていない）
        "noresume" => t("words.csay_noresume").to_owned(),
        "login" => t("words.csay_login").to_owned(),
        "nomodel" => match head {
            Some(h) if !h.is_empty() => tf("words.csay_nomodel_name", &[("m", &(h).to_string())]),
            _ => t("words.csay_nomodel").to_owned(),
        },
        "nodir" => t("words.csay_nodir").to_owned(),
        "none" => t("words.csay_none").to_owned(),
        // サーバー: Claude の裏の会話を PC のターミナルで開いている間は attach しない（ウィンドウを止めない）
        "pcterm" => pcterm().to_owned(),
        w => unk("words.csay_fail", w),
    };
    (s, ok)
}

/// CLI の会話（一覧の印 `o`・バックグラウンドの会話）へ送った訳（csaid・サーバー）。`(字, 送ったか)`。
/// `ok`（送って会話の記録が伸びた）と `maybe`（送ったが記録の伸びを見届けられなかった）だけが「送った」側。送るのに数秒〜30 秒かかる。
pub fn csaid_cli(word: &str) -> Note {
    let sent = matches!(word, "ok" | "maybe");
    let s = match word {
        "ok" => t("words.cli_ok").to_owned(),
        "maybe" => t("words.cli_maybe").to_owned(),
        "stop" => t("words.cli_stop").to_owned(),
        "ro" => t("words.cli_ro").to_owned(),
        "unsafe" => t("words.cli_unsafe").to_owned(),
        "unknown" => t("words.cli_unknown").to_owned(),
        "nohint" => t("words.cli_nohint").to_owned(),
        "busy" => t("words.cli_busy").to_owned(),
        "gone" => t("words.cli_gone").to_owned(),
        "running" => t("words.csay_running").to_owned(),
        "inuse" => t("words.csay_inuse").to_owned(),
        "noadd" => t("words.cli_noadd").to_owned(),
        "deelev" => t("words.cli_deelev").to_owned(),
        "fail" => t("words.cli_fail").to_owned(),
        "none" => t("words.cli_none").to_owned(),
        "slow" => t("words.cli_slow").to_owned(),
        // 止まっている会話を送る時に起こし直す（claude --bg --resume）道の訳（作業フォルダが無い nodir は csaid の字）
        "untrusted" => t("words.cli_untrusted").to_owned(),
        "copy" => t("words.cli_copy").to_owned(),
        "error" => t("words.cli_error").to_owned(),
        // PC で画面（ダイアログ）が開いている・PC で答えが要る画面（打たずに訳）
        "dialog" => t("words.cli_dialog").to_owned(),
        "pcwait" => t("words.cli_pcwait").to_owned(),
        w => return csaid(w, false, None),
    };
    (s, sent)
}

/// 転送の訳（`cfwdd`・caps `xfwd`）。`title` は送り先の会話の題（帯に出す・長い題は 24 字で切る・空は「その会話」）。`cli`＝送り先が CLI の会話（訳の語が `csaid_cli` の言い方）。
/// ok・cut（送ったが末尾を切った）・queued は転送の言い方・busy（前の転送が走っている）・nocan・same・denied は転送だけの語・ほかは今の csay の訳をそのまま流用する。`(字, 転送できたか)`。
pub fn cfwdd(word: &str, title: &str, cli: bool) -> Note {
    let name = {
        let one: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut it = one.chars();
        let cut: String = it.by_ref().take(24).collect();
        match (cut.is_empty(), it.next().is_some()) {
            (true, _) => t("words.fwd_that_chat").to_owned(),
            (false, true) => format!("{cut}…"),
            (false, false) => cut,
        }
    };
    match word {
        "ok" => (tf("words.fwd_ok", &[("t", &name)]), true),
        // サーバーが印と引用を足した後で長さの上限を越えた分の末尾を切って送った
        "cut" => (tf("words.fwd_cut", &[("t", &name)]), true),
        // サーバーは端末ごとに同時に 1 本まで（前の転送を送っている間の次の転送は断る）
        "busy" => (t("words.fwd_busy").to_owned(), false),
        "queued" => (tf("words.fwd_queued", &[("t", &name)]), true),
        "nocan" => (tf("words.fwd_nocan", &[("t", &name)]), false),
        "same" => (t("words.fwd_same").to_owned(), false),
        "denied" => (t("words.fwd_denied").to_owned(), false),
        w if cli => csaid_cli(w),
        w => csaid(w, false, None),
    }
}

/// サーバーの預かり: 編集で入力欄へ戻した時の帯の字（スマホと同じ字）。
pub fn srvq_edited() -> &'static str {
    t("words.srvq_edited")
}

/// サーバーの預かりで、待っている訳が `inuse`（Orca など PC の別の処理がその会話を開いている）の時のカードの字（スマホの `SrvQ.INUSE_NOTE` と同じ字）。
pub fn srvq_inuse() -> &'static str {
    t("words.srvq_inuse")
}

/// サーバーの預かりで、今すぐ送信できない考え中の会話（PC のアプリ・裏で動く会話・許可待ち等・サーバーの訳が running・busy）の待ちのカードの字（スマホの `SrvQ.LATER_NOTE` と同じ字）。
pub fn srvq_later() -> &'static str {
    t("words.srvq_later")
}

/// 「今すぐ送信」が作業を止めて送る会話（サーバーの訳 `confirm`）の時の確かめの字（スマホの `SrvQ.STOP_ASK_*` と同じ字）。
pub fn srvq_stop_title() -> &'static str {
    t("words.srvq_stop_title")
}
pub fn srvq_stop_body() -> &'static str {
    t("words.srvq_stop_body")
}
pub fn srvq_stop_yes() -> &'static str {
    t("words.srvq_stop_yes")
}

/// サーバーの預かりの 1 件の様子（カードの 1 行・スマホの `SrvQ.note` と同じ字）。`now`＝サーバーが今すぐ送信できると言った物。
pub fn srvq_note(state: pc_core::proto::SrvState, why: &str, now: bool) -> String {
    match state {
        pc_core::proto::SrvState::Sending => t("words.srvq_sending").to_owned(),
        pc_core::proto::SrvState::Failed => {
            let note = tf("words.srvq_failed", &[("why", &(srvq_why(why)).to_string())]);
            // 知らない語の訳は、語を乗せた時の説明だけに出す
            if srvq_why_known(why) {
                note
            } else {
                remember_code(&note, if why.is_empty() { "?" } else { why });
                note
            }
        }
        pc_core::proto::SrvState::Wait if why == "inuse" => srvq_inuse().to_owned(),
        // PC で画面が開いている・答えが要る画面・ほかの送れない訳は、訳を言い方で出す
        pc_core::proto::SrvState::Wait if why == "dialog" => t("words.srvq_dialog").to_owned(),
        pc_core::proto::SrvState::Wait if why == "pcwait" => t("words.srvq_pcwait").to_owned(),
        pc_core::proto::SrvState::Wait if SRVQ_WAIT_WHYS.contains(&why) => tf("words.srvq_wait_why", &[("why", &srvq_why(why))]),
        // 考え中の会話（サーバーの訳 running・busy）で今すぐ送信できない時だけ、差し込めない訳を出す
        pc_core::proto::SrvState::Wait if !now && matches!(why, "running" | "busy") => srvq_later().to_owned(),
        pc_core::proto::SrvState::Wait => t("words.srvq_wait").to_owned(),
        pc_core::proto::SrvState::Held => srvq_held().to_owned(),
    }
}

/// 待ちのカードに訳を出す語（サーバー: 起こし直せない・状態が分からない・画面が開いている等）。`inuse`・`running`・`busy` は専用の字がある。
const SRVQ_WAIT_WHYS: [&str; 10] = ["noadd", "unknown", "nodir", "untrusted", "copy", "pcterm", "nosession", "draft", "window", "ime"];

/// 同じ訳の待ちが続いたら知らせを足す分（10 分）。
pub const SRVQ_LONG_MS: i64 = 10 * 60 * 1000;

/// 待ちが 10 分以上続いた時の字（`note` の後ろに足す）。訳が `dialog`・`pcwait`・`SRVQ_WAIT_WHYS` の待ちだけ（考え中・順番待ちは普通なので足さない）。
pub fn srvq_long_note(state: pc_core::proto::SrvState, why: &str, waited_ms: i64, note: &str) -> Option<String> {
    let counts = matches!(why, "dialog" | "pcwait") || SRVQ_WAIT_WHYS.contains(&why);
    (state == pc_core::proto::SrvState::Wait && counts && waited_ms >= SRVQ_LONG_MS)
        .then(|| tf("words.srvq_long", &[("note", note), ("min", &(waited_ms / 60_000).to_string())]))
}

/// `clidlg <会話> close` の訳（`cli did <会話> dlg <語>`）。`(字, 閉じて送れたか)`。
pub fn cli_dlg(word: &str) -> Note {
    match word {
        "ok" => (t("words.dlg_ok").to_owned(), true),
        "gone" => (t("words.dlg_gone").to_owned(), false),
        "pcwait" => (t("words.dlg_pcwait").to_owned(), false),
        "slow" => (t("words.dlg_slow").to_owned(), false),
        "none" => (t("words.dlg_none").to_owned(), true),
        // サーバーが返す残りの語: ターミナルで開いている・前の送信の最中・止めるスイッチ・画面の様子を調べられなかった
        "pcterm" => (t("words.dlg_pcterm").to_owned(), false),
        "busy" => (t("words.dlg_busy").to_owned(), false),
        "stop" => (t("words.dlg_stop").to_owned(), false),
        "error" => (t("words.dlg_error").to_owned(), false),
        w => (unk("words.dlg_fail", w), false),
    }
}

/// サーバーの預かりの、送れなかった訳の語 → ふつうの言葉（スマホの `SrvQ.why` と同じ字）。
/// `srvq_why` が専用の字を持つ語か。
fn srvq_why_known(word: &str) -> bool {
    matches!(word, "gone" | "ro" | "unsafe" | "stop" | "unsure" | "nodir" | "none" | "noq" | "nohint" | "slow" | "deelev" | "badopt" | "noadd" | "unknown" | "untrusted" | "copy" | "running" | "busy" | "dialog" | "pcwait" | "pcterm" | "nosession" | "draft" | "window" | "ime" | "rekey" | "inuse" | "noresume" | "login" | "nomodel")
}

pub fn srvq_why(word: &str) -> String {
    match word {
        "gone" => t("words.srvq_why_gone").to_owned(),
        "ro" => t("words.srvq_why_ro").to_owned(),
        "unsafe" => t("words.srvq_why_unsafe").to_owned(),
        "stop" => t("words.srvq_why_stop").to_owned(),
        "unsure" => t("words.srvq_why_unsure").to_owned(),
        "nodir" => t("words.srvq_why_nodir").to_owned(),
        "none" => t("words.srvq_why_none").to_owned(),
        "noq" => t("words.srvq_why_noq").to_owned(),
        "nohint" => t("words.srvq_why_nohint").to_owned(),
        "slow" => t("words.srvq_why_slow").to_owned(),
        "deelev" => t("words.srvq_why_deelev").to_owned(),
        "badopt" => t("words.srvq_why_badopt").to_owned(),
        "noadd" => t("words.srvq_why_noadd").to_owned(),
        "unknown" => t("words.srvq_why_unknown").to_owned(),
        "untrusted" => t("words.srvq_why_untrusted").to_owned(),
        "copy" => t("words.srvq_why_copy").to_owned(),
        "inuse" => t("words.srvq_why_inuse").to_owned(),
        "noresume" => t("words.srvq_why_noresume").to_owned(),
        "login" => t("words.srvq_why_login").to_owned(),
        "nomodel" => t("words.srvq_why_nomodel").to_owned(),
        "running" => t("words.srvq_why_running").to_owned(),
        "busy" => t("words.srvq_why_busy").to_owned(),
        "dialog" => t("words.srvq_why_dialog").to_owned(),
        "pcwait" => t("words.srvq_why_pcwait").to_owned(),
        "pcterm" => t("words.srvq_why_pcterm").to_owned(),
        "nosession" => t("words.srvq_why_nosession").to_owned(),
        "draft" => t("words.srvq_why_draft").to_owned(),
        "window" => t("words.srvq_why_window").to_owned(),
        "ime" => t("words.srvq_why_ime").to_owned(),
        "rekey" => t("words.srvq_why_rekey").to_owned(),
        _ => t("words.srvq_why_other").to_owned(),
    }
}

/// サーバーの預かりへの頼み（取り消す・今すぐ送信・止めた会話の預かりを戻す＝今すぐ送る・確かめた後の作業を止めて送信）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrvAsk {
    Del,
    Now,
    Go,
    Stop,
}

/// 止めるボタンで止めた会話の預かりの様子の字（スマホの `SrvQ.HOLD_NOTE` と同じ字）。
pub fn srvq_held() -> &'static str {
    t("words.srvq_held")
}

/// サーバーの預かりへの頼みの訳（qed・スマホの `SrvQ.didNote` と同じ字）。
pub fn srvq_did(word: &str, kind: SrvAsk) -> Note {
    let s = match word {
        "ok" if kind == SrvAsk::Now => t("words.qed_now").to_owned(),
        "ok" if kind == SrvAsk::Stop => t("words.qed_stop").to_owned(),
        "ok" if kind == SrvAsk::Go => t("words.qed_go").to_owned(),
        "ok" => t("words.qed_cancelled").to_owned(),
        "gone" => t("words.qed_gone").to_owned(),
        "busy" => t("words.qed_busy").to_owned(),
        "no" if kind == SrvAsk::Stop => t("words.qed_no_stop").to_owned(),
        "no" => t("words.qed_no").to_owned(),
        "stop" => t("words.srvq_why_stop").to_owned(),
        "unsafe" => t("words.srvq_why_unsafe").to_owned(),
        w => unk("words.pc_error", w),
    };
    (s, word == "ok")
}

/// 許可の問いへの答えの訳（cli did … perm）。`allowed`＝許す側を送ったか。
pub fn cli_perm(word: &str, allowed: bool) -> Note {
    match word {
        "ok" => (if allowed { pc_core::terms::allowed() } else { pc_core::terms::denied() }.to_owned(), true),
        "gone" => (t("words.perm_gone").to_owned(), false),
        // 見せた中身と今の問いが違うので答えなかった
        "changed" => (t("act.content_changed").to_owned(), false),
        "idle" => (t("words.perm_idle").to_owned(), false),
        // 止めるスイッチ（strict）の間は許可だけ断る・その問いで選べない答え方
        "stop" => (t("words.perm_stop").to_owned(), false),
        "nokind" => (t("words.perm_nokind").to_owned(), false),
        // Antigravity のアプリの許可は、まだ押さない設定（サーバーの agyperm_live が切）
        "dry" => (t("words.perm_dry").to_owned(), false),
        "unsupported" => (t("words.perm_unsupported").to_owned(), false),
        "busy" => (t("words.perm_busy").to_owned(), false),
        w => (unk("words.perm_fail", w), false),
    }
}

/// 止めるの訳（cli did … stop）。
pub fn cli_stop(word: &str) -> Note {
    match word {
        "ok" => (t("words.stop_ok").to_owned(), true),
        "idle" => (t("words.stop_idle").to_owned(), false),
        "gone" => (t("words.stop_gone").to_owned(), false),
        // 裏の会話（Esc を送った後、まだ考え中）・許可や質問の答え待ち（Esc が答えになり得るので送らない）
        "slow" => (t("words.stop_slow").to_owned(), true),
        "noadd" => (t("words.stop_noadd").to_owned(), false),
        "pcterm" => (t("words.stop_pcterm").to_owned(), false),
        w => (unk("words.stop_fail", w), false),
    }
}

/// 新しい CLI の会話を始めた訳（cli newed）。
pub fn cli_newed(word: &str) -> Note {
    let s = match word {
        "ok" => t("words.new_ok").to_owned(),
        "nodir" => t("words.new_nodir").to_owned(),
        "badopt" => t("words.new_badopt").to_owned(),
        "none" => t("words.new_none").to_owned(),
        "busy" => t("words.new_busy").to_owned(),
        "full" => t("words.new_full").to_owned(),
        // 昇格して動いている PC で、「自動」の会話の子だけ昇格を外して起こせなかった（昇格のまま自動では始めない）
        "deelev" => t("words.new_deelev").to_owned(),
        "error" => t("words.new_error").to_owned(),
        w => unk("words.new_fail", w),
    };
    (s, word == "ok")
}

/// 新しいフォルダを作った訳（cli mkdird・caps `climkdir`）。ok・exists（前に作った物か空の物がもう有った）は成功＝作った（有った）フォルダを選ぶ。
/// taken（元から有る別のフォルダ）は失敗＝選ばない。
pub fn cli_mkdird(word: &str) -> Note {
    let s = match word {
        "ok" => t("words.mkdir_ok").to_owned(),
        "exists" => t("words.mkdir_exists").to_owned(),
        // taken＝元から有る別のフォルダ（前に作った物でも空でもない）＝選ばせない・別の名前にしてもらう
        "taken" => t("words.mkdir_taken").to_owned(),
        "bad" => t("words.mkdir_bad").to_owned(),
        "noparent" => t("words.mkdir_noparent").to_owned(),
        // none＝CLI を扱わないサーバー・stop＝サーバーの設定で止めている（どちらも「作れませんでした」）
        "fail" | "none" | "stop" => t("words.mkdir_fail").to_owned(),
        w => unk("words.mkdir_fail_w", w),
    };
    (s, matches!(word, "ok" | "exists"))
}

/// 選択肢を選んだ訳（answer）。
pub fn answer(word: &str) -> Note {
    let s = match word {
        "ok" => t("words.ans_ok").to_owned(),
        "gone" => t("words.ans_gone").to_owned(),
        "old" => t("words.ans_old").to_owned(),
        "window" => t("words.ans_window").to_owned(),
        "split" => t("words.csay_split").to_owned(),
        "nowin" => t("words.csay_nowin").to_owned(),
        "bad" => t("words.ans_bad").to_owned(),
        w => unk("words.ans_fail", w),
    };
    (s, word == "ok")
}

/// 返事のカードへ書いた訳（said）。
pub fn said(word: &str) -> Note {
    let s = match word {
        "ok" => t("words.said_ok").to_owned(),
        "gone" => t("words.said_gone").to_owned(),
        "old" => t("words.said_old").to_owned(),
        "noadd" => t("words.said_noadd").to_owned(),
        "noq" => t("words.said_noq").to_owned(),
        "unsafe" => t("words.said_unsafe").to_owned(),
        "nosent" => t("words.csay_nosent").to_owned(),
        "split" => t("words.csay_split").to_owned(),
        "nowin" => t("words.csay_nowin").to_owned(),
        w => unk("words.csay_fail", w),
    };
    (s, word == "ok")
}

/// 「PC で開く」の訳（fronted・スマホの `Conv.frontNote` と同じ言い方）。
pub fn fronted(word: &str) -> Note {
    let s = match word {
        "ok" => t("words.front_ok").to_owned(),
        "busy" => t("words.front_busy").to_owned(),
        "gone" => t("words.front_gone").to_owned(),
        "nowin" => t("words.front_nowin").to_owned(),
        "nosession" => t("words.front_nosession").to_owned(),
        "split" => t("words.front_split").to_owned(),
        "window" => t("words.front_window").to_owned(),
        "stop" => t("words.front_stop").to_owned(),
        "cli" => t("words.front_cli").to_owned(),
        w => unk("words.front_fail", w),
    };
    (s, word == "ok")
}

/// 「ターミナルで開く」の訳（topened の語と開き方＝attach・resume は同じ会話・fork は別の会話）。
pub fn topened(word: &str, how: Option<&str>) -> Note {
    let s = match (word, how) {
        ("ok", Some("fork")) => t("words.topen_fork").to_owned(),
        ("ok", _) => t("words.topen_ok").to_owned(),
        ("nocli", _) => t("words.topen_nocli").to_owned(),
        ("stop", _) => t("words.topen_stop").to_owned(),
        ("gone", _) => t("words.topen_gone").to_owned(),
        ("none", _) => t("words.topen_none").to_owned(),
        ("busy", _) => t("words.topen_busy").to_owned(),
        ("deelev", _) => t("words.topen_deelev").to_owned(),
        (w, _) => unk("words.topen_fail", w),
    };
    (s, word == "ok")
}

/// ファイルの中身を取れなかった訳（`oerr` の語・カードに出す短い字）。
pub fn obj_err(word: &str) -> String {
    match word {
        "stop" => t("words.obj_stop").to_owned(),
        "busy" => t("words.obj_busy").to_owned(),
        "gone" => t("words.obj_gone").to_owned(),
        "deny" => t("words.obj_deny").to_owned(),
        "big" => t("words.obj_big").to_owned(),
        "bad" => t("words.obj_bad").to_owned(),
        "error" => t("words.obj_error").to_owned(),
        "timeout" => t("words.obj_timeout").to_owned(),
        w => unk("words.obj_fail", w),
    }
}

/// ターミナルを開けない・打てない訳（`terr` の語・スマホの `Term.errNote` と同じ言い方）。
pub fn term_err(word: &str) -> String {
    match word {
        "off" => t("words.term_off").to_owned(),
        "dup" => t("words.term_dup").to_owned(),
        "conn" => t("words.term_conn").to_owned(),
        "full" => t("words.term_full").to_owned(),
        "fail" => t("words.term_fail").to_owned(),
        "deelev" => t("words.term_deelev").to_owned(),
        "none" => t("words.term_none").to_owned(),
        "busy" => t("words.term_busy").to_owned(),
        // 会話の続き（`tconv`・サーバー）を開けない訳（「ターミナルで開く」と同じ言い方）
        "convbusy" => t("words.topen_busy").to_owned(),
        "gone" => t("words.topen_gone").to_owned(),
        "nocli" => t("words.topen_nocli").to_owned(),
        "nocliexe" => t("words.topen_none").to_owned(),
        w => unk("words.term_fail_w", w),
    }
}

/// ターミナルが終わった訳（`tend` の終わりの番号）。
pub fn term_end(code: i64) -> String {
    match code {
        -1 => t("words.tend_idle").to_owned(),
        -2 => t("words.tend_closed").to_owned(),
        -3 => t("words.tend_server").to_owned(),
        c => tf("words.tend_code", &[("c", &(c).to_string())]),
    }
}

/// サーバーが断った（`ng <訳>`）。
pub fn ng(why: &str) -> String {
    match why {
        "form" => t("words.ng_form").to_owned(),
        "watch" => t("words.ng_watch").to_owned(),
        "used" => t("words.ng_used").to_owned(),
        w => unk("words.ng_other", w),
    }
}

/// バナーに出す「つながりの訳」（つながらない時・登録のやり直しが要る時）。
pub fn down(state: pc_core::link::State) -> String {
    use pc_core::link::State;
    match state {
        State::BadPin => t("words.down_badpin").to_owned(),
        State::BadKey => t("words.down_badkey").to_owned(),
        State::BadTime => t("words.down_badtime").to_owned(),
        _ => t("words.down_other").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srvq_wait_note_shows_inuse() {
        use pc_core::proto::SrvState::{Failed, Sending, Wait};
        assert_eq!(srvq_note(Wait, "inuse", false), "PC の別のアプリ（Orca など）がこの会話を開いているため待っています（閉じると送信）");
        assert_eq!(srvq_note(Wait, "", true), "後で送ります（作業の区切りで PC が送信）", "訳が無ければ今の字");
        assert_eq!(srvq_note(Wait, "running", true), "後で送ります（作業の区切りで PC が送信）", "ほかの訳の待ちは今の字");
        assert_eq!(srvq_note(Wait, "running", false), "作業中は差し込めないため、区切りで PC が送信します", "考え中で今すぐ送信できない会話は訳を出す");
        assert_eq!(srvq_note(Wait, "busy", false), "作業中は差し込めないため、区切りで PC が送信します");
        assert_eq!(srvq_note(Wait, "", false), "後で送ります（作業の区切りで PC が送信）", "まだ試していない・考え中でない待ちには出さない");
        assert_eq!(srvq_note(Wait, "pcterm", false), "送れずに待っています（PC のターミナルで開いています）", "0.9.36: 送れない訳は言い方で出す");
        assert_eq!(srvq_note(Sending, "inuse", false), "送信中…", "送っている最中は訳があっても今の字");
        assert_eq!(srvq_note(Failed, "inuse", false), "送れませんでした（PC の別の画面で開いています）", "開いている会話で送れなかった行");
        assert_eq!(srvq_note(Failed, "zzz", false), "送れませんでした（PC でエラーが起きました（原因が分かりませんでした））", "知らない語の訳は「原因が分かりませんでした」（語は乗せた時の説明だけ）");
        assert_eq!(code_of(&srvq_note(Failed, "zzz", false)).as_deref(), Some("zzz"));
    }

    #[test]
    fn the_new_wait_words_of_the_receiver_and_rekey_have_their_own_text() {
        use pc_core::proto::SrvState::{Failed, Wait};
        for (why, text) in [("draft", "PC の入力欄に書きかけがあります"), ("window", "PC の画面を切り替えられません"), ("ime", "PC で文字を変換中です")] {
            assert_eq!(srvq_note(Wait, why, false), format!("送れずに待っています（{text}）"), "{why}");
            assert!(srvq_long_note(Wait, why, SRVQ_LONG_MS, "x").is_some(), "{why}: 長く続いたら知らせる");
        }
        assert_eq!(srvq_note(Failed, "rekey", false), "送れませんでした（連携し直したため送っていません）");
        assert_eq!(code_of(&srvq_note(Failed, "rekey", false)), None, "知っている語");
    }

    #[test]
    fn forward_words_say_the_target_and_reuse_the_csay_words_for_the_rest() {
        assert_eq!(cfwdd("ok", "価格リサーチ", false), ("価格リサーチ へ転送しました".to_owned(), true));
        assert_eq!(cfwdd("queued", "価格リサーチ", false), ("価格リサーチ は作業中のため PC が預かりました".to_owned(), true));
        assert_eq!(cfwdd("cut", "価格リサーチ", false), ("価格リサーチ へ転送しました（長いので末尾を切りました）".to_owned(), true));
        assert_eq!(cfwdd("busy", "価格リサーチ", false), ("前の転送を送っています（少し待ってからもう一度）".to_owned(), false));
        assert_eq!(cfwdd("busy", "価格リサーチ", true), cfwdd("busy", "価格リサーチ", false), "busy は転送の語（CLI の会話の csay の busy の字にしない）");
        // 題が空・長い題・空白の混じった題
        assert_eq!(cfwdd("ok", "", false).0, "その会話 へ転送しました");
        assert_eq!(cfwdd("ok", &"あ".repeat(30), false).0, format!("{}… へ転送しました", "あ".repeat(24)));
        assert_eq!(cfwdd("ok", "a\n b", false).0, "a b へ転送しました");
        // 転送だけの語は送っていない側
        for w in ["nocan", "same", "denied"] {
            let (s, ok) = cfwdd(w, "題", false);
            assert!(!ok && s.contains("転送") && !s.contains(w), "{w}: {s}");
        }
        // ほかの語は csay の訳のまま（送り先が CLI の会話なら csaid_cli の言い方）
        assert_eq!(cfwdd("full", "題", false), csaid("full", false, None));
        assert_eq!(cfwdd("running", "題", false), csaid("running", false, None));
        assert_eq!(cfwdd("running", "題", true), csaid_cli("running"));
        assert_eq!(cfwdd("later", "題", false), csaid("later", false, None), "later は csay の訳（送った側）");
        assert!(cfwdd("zzz", "題", false).0.contains("原因が分かりませんでした"));
    }

    #[test]
    fn known_words_have_messages_and_only_ok_is_success() {
        assert_eq!(csaid("ok", false, None), ("PC へ送りました".to_owned(), true));
        assert!(csaid("ok", true, Some("次へ")).0.contains("次へ"));
        for w in ["gone", "ro", "noadd", "running", "busy", "unsafe", "nohint", "error", "zzz"] {
            let (s, ok) = csaid(w, false, None);
            assert!(!ok && !s.is_empty(), "{w}");
        }
        assert!(csaid("zzz", false, None).0.contains("原因が分かりませんでした"));
        // Codex の会話をサーバーの Codex CLI で続ける時の訳（送っていない側）
        assert!(csaid("inuse", false, None).0.starts_with("この会話は PC の別の画面で開いているため、Wa-Ai からは送れません"));
        for w in ["inuse", "nodir", "none"] {
            let (s, ok) = csaid(w, false, None);
            assert!(!ok && !s.contains(w), "{w}: {s}");
        }
        assert!(csaid_cli("none").0.contains("claude（CLI）"), "CLI の会話の none は今まで通り");
        assert!(csaid("unsafe", false, None).0.contains("改行") && csaid("unsafe", false, None).0.contains("CLI の会話"), "断った訳に改行も入る");
        // CLI の会話へ送った訳（サーバー）: 送った側は ok・maybe だけ・どの語にも字がある・知らない語は元の言い方へ
        assert_eq!(csaid_cli("ok"), ("CLI の会話へ送りました".to_owned(), true));
        assert!(csaid_cli("maybe").1 && csaid_cli("maybe").0.contains("確かめきれません"));
        for w in ["stop", "ro", "unsafe", "unknown", "nohint", "busy", "gone", "running", "noadd", "deelev", "fail", "none", "slow", "error", "untrusted", "copy", "nodir"] {
            let (s, ok) = csaid_cli(w);
            assert!(!ok && !s.is_empty(), "{w}");
            assert!(!s.contains('札') && !s.contains("受け口"), "画面の言葉は一般の用語: {s}");
        }
        assert!(csaid_cli("dialog").0.contains("画面（ダイアログ）") && csaid_cli("pcwait").0.contains("答えが要る画面") && !csaid_cli("dialog").1 && !csaid_cli("pcwait").1);
        assert!(csaid_cli("zzz").0.contains("原因が分かりませんでした") && !csaid_cli("zzz").1);
        assert!(cli_perm("ok", true).1 && cli_perm("ok", true).0 == "許可しました");
        assert_eq!(cli_perm("ok", false).0, "拒否しました");
        assert!(cli_perm("unsupported", true).0.contains("PC の画面で答えてください") && cli_perm("busy", true).0.contains("もう一度"));
        for w in ["inuse", "noresume", "login"] {
            assert!(csaid(w, false, None).0.contains("送っていません") && !srvq_why(w).contains(w), "{w}");
        }
        assert!(csaid("inuse", false, None).0 == csaid_cli("inuse").0 && !srvq_why("nomodel").contains("nomodel"));
        assert!(csaid("nomodel", false, Some("Gemini Neon")).0.starts_with("元のモデル（Gemini Neon）で続けられないため送っていません"));
        assert!(csaid("nomodel", false, None).0.contains("送っていません") && !csaid("nomodel", false, None).1);
        let dry = cli_perm("dry", true);
        assert!(!dry.1 && dry.0.contains("PC の画面で答えてください") && !dry.0.contains("dry"), "{dry:?}");
        assert!(!cli_perm("gone", true).1);
        assert!(cli_newed("ok").1 && !cli_newed("badopt").1);
        // 新しいフォルダの訳: ok・exists（前に作った物か空の物）は成功・taken（元から有る別のフォルダ）は失敗で別の名前を頼む
        assert_eq!(cli_mkdird("exists"), ("同じ名前のフォルダがもうあります（それを選びました）".to_owned(), true));
        assert_eq!(cli_mkdird("taken"), ("同じ名前のフォルダがもうあります（別の名前にしてください）".to_owned(), false));
        assert!(cli_mkdird("ok").1 && !cli_mkdird("bad").1 && !cli_mkdird("zzz").1);
        assert!(!answer("window").1 && said("ok").1);
        assert_eq!(fronted("ok"), ("PC で前に出しました".to_owned(), true));
        assert!(fronted("cli").0.contains("CLI") && !fronted("cli").1);
        assert!(fronted("zzz").0.contains("原因が分かりませんでした") && !fronted("zzz").1);
        // サーバー: PC のターミナルで開いている裏の会話へは送らない・止めない
        assert_eq!(csaid_cli("pcterm"), (pcterm().to_owned(), false));
        assert_eq!(csaid("pcterm", false, None), (pcterm().to_owned(), false));
        assert!(!cli_stop("pcterm").1 && cli_stop("pcterm").0.contains("PC のターミナル"));
        // アプリの 2 画面でその会話を見分けられない＝「1 画面で開いて」を出す（知らない語の「原因が分かりません」にしない）
        for n in [csaid("split", false, None), answer("split"), said("split"), fronted("split")] {
            assert!(n.0.contains("2 画面") && n.0.contains("1 画面") && !n.1, "{n:?}");
        }
        // ウィンドウが見つからない（nowin）も「原因が分かりません」にしない
        for n in [csaid("nowin", false, None), answer("nowin"), said("nowin"), fronted("nowin")] {
            assert!(n.0.contains("Claude のアプリ") && !n.0.contains("原因が分かりませんでした") && !n.1, "{n:?}");
        }
    }
}
