//! サーバーの預かり（サーバーの caps `srvq`）の
//! 行の読みと命令の作り（入出力なし）。
//!
//! - `srvq 1` … 接続ごとに 1 回言う。言った接続の `csay` は、相手が作業中でも断られずにサーバーが預かる（`csaid <会話> queued .`・いっぱいなら `full`）
//!   ＝PC 版は自分で預からずにすぐ送る（閉じても・つながりが切れても、区切りが付いたらサーバーが送る）。言うと今の預かりの全部が来る。
//! - `q <local_id> <番号 12 桁> <wait|send|fail> <預かった ms> <訳の語|-> <割り込める 0|1> <文の b64>` … 1 件（その会話の並びの順に来る）。
//! - `qn <local_id> <番号,…|->` … その会話の今の全部（無い番号は消えた・`q` の後に来る）。
//! - `qed <番号> <語>` … `qdel <番号>`（取り消す）・`qnow <番号>`（今すぐ送信）・`qstop <番号>`（作業を止めて送信）の訳。
//!   `qnow` の訳 `confirm` ＝ 途中へ足せない AI（ACP の CLI・Antigravity）の会話＝作業を止めて送る（画面が確かめてから `qstop`）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。どの端末が預けた物も来る（スマホで預けた物も PC 版に出る）。

use super::{num, unb64, valid_lid, CmdError, Msg};

/// `srvq 1`: この接続の作業中の文をサーバーに預けてもらい、今の預かり（`q`・`qn`）を受ける。**接続ごとに 1 回**（caps `srvq` を言うサーバーにだけ）。
pub const CMD_SRVQ: &str = "srvq 1";
/// `clidlg 1`（サーバー・caps `clidlg`）: この接続で、画面（ダイアログ）まわりの新しい語（csaid・cmsaid・q の why の dialog・pcwait・dlgclosed・rwhy の nodir/running）を返してもらう。
/// 言わない接続へは、サーバーが古い語に写して返す（dialog→unknown・pcwait→noadd 等）。接続ごとに言い、切れたら忘れる。
pub const CMD_CLIDLG_ON: &str = "clidlg 1";
/// 1 つの会話に持つ数の上限（サーバーは 10・それより多い行は捨てる）。
pub const SRVQ_KEEP: usize = 50;

/// 預かりの様子。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrvState {
    /// 区切りを待っている。
    Wait,
    /// 止めるボタンで番を止めた会話の預かり（送らずに待つ・その会話へ次の文を送るか `qgo`＝「今すぐ送る」で戻る）。
    Held,
    /// 今送っている最中（取り消せない）。
    Sending,
    /// 送れなかった（訳の語つき・端末が消すか直すまで残る）。
    Failed,
}

/// 預かっている 1 件（`q` の行）。
#[derive(Debug, Clone, PartialEq)]
pub struct SrvItem {
    pub lid: String,
    pub id: String,
    pub state: SrvState,
    /// 預かった時刻（ms）。
    pub at: u64,
    /// 送れなかった訳の語（無ければ空）。
    pub why: String,
    /// 今すぐ送信できる（サーバーが起こした CLI の会話が考え中で番がある＝差し込める会話と、作業を止めて送る会話の両方）。
    pub now: bool,
    pub text: String,
}

/// 番号の形（12 桁の小文字の 16 進）。
pub fn valid_srvq_id(s: &str) -> bool {
    s.len() == 12 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.bytes().all(|c| c.is_ascii_lowercase())
}

/// `q …`。
pub fn parse_q(p: &[&str]) -> Option<Msg> {
    if p.len() != 8 || !valid_lid(p[1]) || !valid_srvq_id(p[2]) || !(p[5] == "-" || word(p[5])) || !matches!(p[6], "0" | "1") {
        return None;
    }
    let state = match p[3] {
        "wait" => SrvState::Wait,
        "hold" => SrvState::Held,
        "send" => SrvState::Sending,
        "fail" => SrvState::Failed,
        _ => return None,
    };
    let text = if p[7] == "." { String::new() } else { unb64(p[7])? };
    Some(Msg::SrvQ(SrvItem {
        lid: p[1].to_string(),
        id: p[2].to_string(),
        state,
        at: num(p[4])?,
        why: if p[5] == "-" { String::new() } else { p[5].to_string() },
        now: p[6] == "1",
        text,
    }))
}

/// `qn <local_id> <番号,…|->`。
pub fn parse_qn(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_lid(p[1]) {
        return None;
    }
    let ids: Vec<String> = if p[2] == "-" { vec![] } else { p[2].split(',').map(str::to_string).collect() };
    if ids.len() > SRVQ_KEEP || !ids.iter().all(|i| valid_srvq_id(i)) {
        return None;
    }
    Some(Msg::SrvQList { lid: p[1].to_string(), ids })
}

/// `qed <番号> <語>`。
pub fn parse_qed(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_srvq_id(p[1]) || !word(p[2]) {
        return None;
    }
    Some(Msg::SrvQDid { id: p[1].to_string(), word: p[2].to_string() })
}

/// `qdel <番号>`（取り消す）・`qnow <番号>`（今すぐ送信）。番号の形が違えば `BadId`（送らない）。
/// `qgo <番号>`: 止めるボタンで止めた会話の預かりを戻す（その会話の「今すぐ送る」）。番号の形が違えば `BadId`（送らない）。
pub fn cmd_srvq_go(id: &str) -> Result<String, CmdError> {
    if !valid_srvq_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("qgo {id}"))
}

/// `qstop <番号>`: 作業を止めて送る（`qnow` が `confirm` と答えた会話・画面で確かめた後だけ）。番号の形が違えば `BadId`（送らない）。
pub fn cmd_srvq_stop(id: &str) -> Result<String, CmdError> {
    if !valid_srvq_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("qstop {id}"))
}

/// `clidlg <会話> close`（caps `clidlg`）: PC で開いたままの画面（確かめのダイアログ）をサーバーに閉じてもらい、閉じたのを確かめてから預かりを送ってもらう。
/// サーバーは許可・問いの画面・入力欄は閉じない（訳の語を返す）。会話の番号の形が違えば `BadId`（送らない）。
pub fn cmd_clidlg_close(lid: &str) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("clidlg {lid} close"))
}

pub fn cmd_srvq_ask(id: &str, now: bool) -> Result<String, CmdError> {
    if !valid_srvq_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("{} {id}", if now { "qnow" } else { "qdel" }))
}
