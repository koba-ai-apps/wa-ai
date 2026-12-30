//! PC のターミナル（PowerShell・サーバーの口 `term2`・正は `pc-remote/README.md` の「ターミナル」の節）の今。一度に 1 つ。
//!
//! - 開く: `tnew <番> - <列> <行>`（作業フォルダはホーム）→ `tok`（開いた）か `terr`（断られた）。番は開くたびに新しい数（前の端末の `tend` と取り違えない）。
//! - 打つ: `tin`（4096 バイトずつ）。直に打ったキー・貼り付け（`TermKeys`）はそのまま・「1 行ずつ入力」の欄（`TermInput`）は最後に Enter。
//!   Ctrl+C は `\x03`。閉じる: `tclose`（PC の端末も閉じる＝子の木ごと止まる）。
//! - 開いている間はカーソルを反転で描く（`Screen::styled_cursor`）・相手が頼んだ型（貼り付け・カーソルキー）を `TermView::modes` で渡す。
//! - 出力（`tout`）は `pc_core::screen::Screen` が色つきの字にする（`styled`＝字と同じ色の続き）。`tend` で閉じた訳を出す。
//! - つながりが切れた・ウィンドウを最小化した（主の接続を閉じる）時は「閉じました」にする（サーバーはその接続の端末を全部閉じている）。
//!   画面のロックは `tclose` を送って閉じる（接続は残る）。PC が一覧から消えた時も閉じた形。
//! - ウィンドウの幅が変わったら `tsize`（`tok` の後だけ）。出力で字が変わった時だけ画面の形を作り直す（`Screen::take_changed`）。
//! - **打った字も出力もメモリだけ**（ファイル・記録・帯に出さない）。

use super::pc::{Effect, PcState, band};
use super::words;
use pc_core::i18n::t as tr;
use crate::model as m;
use pc_core::proto::{self, Msg};
use pc_core::screen::Screen;

pub(super) struct TermSess {
    pub pc_id: String,
    pub num: u32,
    screen: Screen,
    state: m::TermState,
    /// 画面の形を作り直す（出力・様子が変わった）。
    pub dirty: bool,
}

impl TermSess {
    /// 開くのを頼む（サーバーが `term2` を言わない・つながっていない時は送らずに閉じた形で作る）。
    /// `conv`＝その会話の続きを動かす（`tconv`・サーバーが言わなければ送らない）。
    pub fn open(pc: &PcState, num: u32, conv: Option<&str>, cols: u16, rows: u16, out: &mut Vec<Effect>) -> TermSess {
        let cmd = match conv {
            Some(lid) => proto::cmd_tconv(num, lid, cols, rows),
            None => proto::cmd_tnew(num, cols, rows),
        };
        let can = conv.is_none() || pc.caps.as_ref().is_some_and(|c| c.can_tconv());
        let sent = can && cmd.is_ok_and(|c| pc.send(&c, out));
        let state = if sent { m::TermState::Opening } else { m::TermState::Closed(tr("term.no_use").to_owned()) };
        TermSess { pc_id: pc.id.clone(), num, screen: Screen::new(cols, rows), state, dirty: true }
    }

    pub(super) fn closed(&self) -> bool {
        matches!(self.state, m::TermState::Closed(_))
    }

    fn close_as(&mut self, why: impl Into<String>) {
        self.state = m::TermState::Closed(why.into());
        self.dirty = true;
    }

    /// サーバーの行。ターミナルの行（`tok`・`terr`・`tout`・`tend`）なら true（ほかの番の物は捨てる）。
    pub fn on_msg(&mut self, msg: &Msg, out: &mut Vec<Effect>) -> bool {
        match msg {
            Msg::TtyOk { num, .. } if *num == self.num => {
                if !self.closed() {
                    self.state = m::TermState::Open;
                    self.dirty = true;
                }
            }
            Msg::TtyErr { num, word } if *num == self.num => {
                if word == "busy" {
                    out.push(band(words::term_err(word), false)); // 開いたまま（その入力だけ届かなかった）
                } else if !self.closed() {
                    self.close_as(words::term_err(word));
                }
            }
            Msg::TtyOut { num, data } if *num == self.num => {
                let modes = self.screen.modes();
                self.screen.feed(data);
                // 字かカーソルが変わった時だけ作り直す（色だけの出力では描き直さない）・相手が頼んだ型が替わった時も
                self.dirty |= self.screen.take_changed() || modes != self.screen.modes();
            }
            Msg::TtyEnd { num, code } if *num == self.num => {
                if !self.closed() {
                    self.close_as(words::term_end(*code));
                }
            }
            Msg::TtyOk { .. } | Msg::TtyErr { .. } | Msg::TtyOut { .. } | Msg::TtyEnd { .. } => {}
            _ => return false,
        }
        true
    }

    /// つながりが切れた・ウィンドウを最小化した（サーバーはその接続の端末を全部閉じている）。
    pub fn on_down(&mut self, why: &str) {
        if !self.closed() {
            self.close_as(why);
        }
    }

    /// 打つ（最後に Enter）。閉じている時は帯で言う。
    pub fn input(&mut self, pc: &PcState, text: &str, out: &mut Vec<Effect>) {
        self.input_as(pc, text, true, out);
    }

    fn input_as(&mut self, pc: &PcState, text: &str, enter: bool, out: &mut Vec<Effect>) {
        if self.closed() {
            out.push(band(tr("term.closed_hint"), false));
            return;
        }
        let Ok(lines) = proto::cmd_tin(self.num, text, enter) else { return };
        for l in lines {
            if !pc.send(&l, out) {
                self.close_as(tr("term.closed_link"));
                return;
            }
        }
    }

    /// 直に打ったキー・貼り付け（VT の印にした字をそのまま・Enter は足さない・4096 バイトずつ）。空は送らない。閉じている時は帯で言う。
    pub fn keys(&mut self, pc: &PcState, text: &str, out: &mut Vec<Effect>) {
        if text.is_empty() {
            return;
        }
        self.input_as(pc, text, false, out);
    }

    /// Ctrl+C（中断）。
    pub fn ctrl_c(&mut self, pc: &PcState, out: &mut Vec<Effect>) {
        if self.closed() {
            return;
        }
        if !proto::cmd_tctrl_c(self.num).is_ok_and(|c| pc.send(&c, out)) {
            self.close_as(tr("term.closed_link"));
        }
    }

    /// ウィンドウの大きさが変わった（`tsize`・`tok` の後の開いている間だけ＝開く前はサーバーにまだ番が無く `terr none` になる・同じ大きさは送らない）。
    pub fn resize(&mut self, pc: &PcState, cols: u16, rows: u16, out: &mut Vec<Effect>) {
        if self.state != m::TermState::Open || (usize::from(cols), usize::from(rows)) == (self.screen.cols(), self.screen.rows()) {
            return;
        }
        if proto::cmd_tsize(self.num, cols, rows).is_ok_and(|c| pc.send(&c, out)) {
            self.screen.resize(cols, rows);
            self.dirty |= self.screen.take_changed();
        }
    }

    /// 閉じる（PC の端末も閉じる）。閉じた後の `tend` は番が違うので来ても捨てる（`Bridge` がこの組を外す）。
    pub fn close(&mut self, pc: &PcState, out: &mut Vec<Effect>) {
        self.close_why(pc, words::term_end(-2), out);
    }

    /// 訳を付けて閉じる（PC の端末も閉じる＝画面のロック等・接続は残っている時）。
    pub fn close_why(&mut self, pc: &PcState, why: impl Into<String>, out: &mut Vec<Effect>) {
        if !self.closed() {
            if let Ok(c) = proto::cmd_tclose(self.num) {
                pc.send(&c, out);
            }
            self.close_as(why);
        }
    }

    /// 開くのを頼んだ PC が一覧から消えていた（送らずに閉じた形で作る＝画面は「閉じました」を出す）。
    pub fn gone(pc_id: &str, num: u32, cols: u16, rows: u16) -> TermSess {
        let state = m::TermState::Closed(tr("term.pc_unlisted").to_owned());
        TermSess { pc_id: pc_id.to_owned(), num, screen: Screen::new(cols, rows), state, dirty: true }
    }

    /// 画面の形（開いている間だけカーソルを反転で描く・最初の見える字が来るまでは描かない＝画面は「接続中…」を出し続ける）。
    pub fn view(&self) -> m::TermView {
        let cursor = self.state == m::TermState::Open && self.screen.has_text();
        let (text, spans) = if cursor { self.screen.styled_cursor() } else { self.screen.styled() };
        m::TermView { pc_id: self.pc_id.clone(), text, spans, state: self.state.clone(), modes: self.screen.modes() }
    }
}
