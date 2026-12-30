//! 並びの表。会話の頭と「⋯」・後で送る行・一覧の行の右クリックはここの順だけで出し、
//! 確かめのウィンドウは `confirm_row`（右寄せで「キャンセル → 実行」）を通す。画面の側で順を書かない。
//! 左から（上から）の順＝読み上げの順＝Tab の順（部品はこの順に作る）。

use super::skin::{BtnRole, Skin};
use eframe::egui::{self, Key, Modifiers};

/// 会話の頭の右の物と「⋯」の中の物。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HeadItem {
    /// 「⋯」（狭い頭だけ・畳んだ物の場所＝右の物の一番左）。
    More,
    Level,
    OpenOnPc,
    OpenTerminal,
    Handoff,
    Terminal,
    Sidebar,
    Split,
    /// 枠の入れ替え（左右・上下）。「⋯」だけ。
    Swap,
    /// 別のウィンドウで開く。「⋯」だけ。
    Float,
    /// Wa-Ai に戻す（外に出したウィンドウの右の端）。
    Dock,
    Close,
}

/// 会話の頭と「⋯」の並び（左→右・上→下）。
pub(super) const HEAD_ORDER: [HeadItem; 12] = [
    HeadItem::More,
    HeadItem::Level,
    HeadItem::OpenOnPc,
    HeadItem::OpenTerminal,
    HeadItem::Handoff,
    HeadItem::Terminal,
    HeadItem::Sidebar,
    HeadItem::Split,
    HeadItem::Swap,
    HeadItem::Float,
    HeadItem::Dock,
    HeadItem::Close,
];

impl HeadItem {
    /// 群の番号。群の境目に細い線（「⋯」の中は区切り線）。
    pub(super) fn group(self) -> u8 {
        match self {
            HeadItem::More | HeadItem::Level => 0,
            HeadItem::OpenOnPc | HeadItem::OpenTerminal | HeadItem::Handoff => 1,
            HeadItem::Terminal | HeadItem::Sidebar => 2,
            HeadItem::Split | HeadItem::Swap | HeadItem::Float | HeadItem::Dock | HeadItem::Close => 3,
        }
    }
}

/// この枠の会話の頭に出し得る物。
#[derive(Clone, Copy, Default)]
pub(super) struct HeadHas {
    pub open_on_pc: bool,
    pub open_terminal: bool,
    pub handoff: bool,
    pub terminal: bool,
    pub float: bool,
    pub can_close: bool,
    pub can_float: bool,
    pub swap: bool,
}

impl HeadHas {
    fn has(&self, item: HeadItem) -> bool {
        match item {
            HeadItem::More | HeadItem::Level | HeadItem::Sidebar => true,
            HeadItem::OpenOnPc => self.open_on_pc,
            HeadItem::OpenTerminal => self.open_terminal,
            HeadItem::Handoff => self.handoff,
            HeadItem::Terminal => self.terminal,
            HeadItem::Split => !self.float,
            HeadItem::Swap => self.swap,
            HeadItem::Float => self.can_float,
            HeadItem::Dock => self.float,
            HeadItem::Close => !self.float && self.can_close,
        }
    }
}

/// 頭に出すか。`compact`＝狭い頭（「⋯」あり）・`folded_side`＝サイドバーのボタンも畳んだ。
fn on_head(item: HeadItem, compact: bool, folded_side: bool) -> bool {
    match item {
        HeadItem::More => compact,
        HeadItem::Sidebar => !(compact && folded_side),
        HeadItem::Close | HeadItem::Dock => true,
        HeadItem::Swap | HeadItem::Float => false,
        HeadItem::Level | HeadItem::OpenOnPc | HeadItem::OpenTerminal | HeadItem::Handoff | HeadItem::Terminal | HeadItem::Split => !compact,
    }
}

/// 頭に並べる物（左→右）。
pub(super) fn head(has: &HeadHas, compact: bool, folded_side: bool) -> Vec<HeadItem> {
    HEAD_ORDER.into_iter().filter(|&i| has.has(i) && on_head(i, compact, folded_side)).collect()
}

/// 「⋯」に並べる物（上→下・頭に出ている物は出さない）。
pub(super) fn menu(has: &HeadHas, folded_side: bool) -> Vec<HeadItem> {
    HEAD_ORDER.into_iter().filter(|&i| i != HeadItem::More && has.has(i) && !on_head(i, true, folded_side)).collect()
}

/// 後で送る行の右のボタン。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum QueueBtn {
    Edit,
    /// PC で開いた画面を閉じてもらって送る（PC 預かりだけ）。
    CloseSend,
    /// 今すぐ送る（止めた会話の預かりでは再開）。
    Now,
    Remove,
}

/// この端末の分の行（左→右）。
pub(super) const QUEUE_LOCAL: [QueueBtn; 3] = [QueueBtn::Edit, QueueBtn::Now, QueueBtn::Remove];
/// PC が預かっている分の行（左→右）。
pub(super) const QUEUE_PC: [QueueBtn; 4] = [QueueBtn::Edit, QueueBtn::CloseSend, QueueBtn::Now, QueueBtn::Remove];

/// 一覧の行の右クリックの項目。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RowItem {
    OpenTab,
    OpenWindow,
    Pin,
    /// プロジェクトへ移動（下の段に移し先の並び）。
    Move,
    Rename,
    Keepalive,
    Archive,
}

/// 一覧の行の右クリックの並び（上→下）。内側の並びが 1 つの群（群の間に区切り線）。
pub(super) const ROW_MENU: [&[RowItem]; 3] = [
    &[RowItem::OpenTab, RowItem::OpenWindow],
    &[RowItem::Pin, RowItem::Move, RowItem::Rename, RowItem::Keepalive],
    &[RowItem::Archive],
];

/// 開いた直後、実行のボタンを受けない秒数（今までと左右が逆＝慣れた位置の連打で実行しない）。
pub(super) const CONFIRM_GUARD_SECS: f64 = 0.3;

/// 確かめのウィンドウの下の行。
pub(super) struct Confirm<'a> {
    /// ウィンドウごとの名札（開いた回を見分ける）。
    pub id: egui::Id,
    pub cancel: &'a str,
    pub cancel_role: BtnRole,
    pub run: &'a str,
    pub run_role: BtnRole,
    pub can_run: bool,
    /// 取り返しのつかない操作: 開いた時はキャンセルにフォーカスを置く（Enter で実行されない）。
    pub danger: bool,
    /// ウィンドウでない確かめ（帯・行）: Esc をここで受けてキャンセルにする（ウィンドウはウィンドウの側で受ける）。
    pub esc: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Cancel,
    Run,
}

/// 確かめの行の覚え（前に描いた回・開いた回・開いた時刻・行の幅）。
#[derive(Clone, Copy)]
struct Seen {
    last: u64,
    opened: u64,
    at: f64,
    width: f32,
}

/// 確かめの行: 残りの幅の右寄せで「キャンセル → 実行」。横並び（`ui.horizontal`）の中で呼ぶ。
pub(super) fn confirm_row(ui: &mut egui::Ui, skin: &Skin, c: Confirm<'_>) -> Option<Choice> {
    let frame = ui.ctx().cumulative_frame_nr();
    let now = ui.input(|i| i.time);
    let key = c.id.with("confirm_row");
    let mut seen = match ui.data(|d| d.get_temp::<Seen>(key)) {
        Some(s) if s.last + 1 >= frame => s,
        _ => Seen { last: frame, opened: frame, at: now, width: 0.0 },
    };
    seen.last = frame;
    ui.add_space((ui.available_width() - seen.width).max(0.0));
    let cancel = skin.btn(ui, true, c.cancel, c.cancel_role);
    let run = skin.btn(ui, c.can_run, c.run, c.run_role);
    let width = run.rect.right() - cancel.rect.left();
    if (width - seen.width).abs() > 0.5 {
        // 右寄せの幅は前の回の値＝変わった回の描きは捨てる
        seen.width = width;
        ui.ctx().request_discard("確かめの行の幅が変わった");
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(key, seen));
    if c.danger && seen.opened == frame {
        cancel.request_focus();
    }
    let esc = c.esc && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    if cancel.clicked() || esc {
        Some(Choice::Cancel)
    } else if run.clicked() && now - seen.at >= CONFIRM_GUARD_SECS {
        Some(Choice::Run)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HeadItem as H;

    #[test]
    fn the_head_and_the_more_menu_share_one_order_and_never_show_the_same_thing_twice() {
        for bits in 0..256u32 {
            let b = |i: u32| bits & (1 << i) != 0;
            let has = HeadHas { open_on_pc: b(0), open_terminal: b(1), handoff: b(2), terminal: b(3), float: b(4), can_close: b(5), can_float: b(6), swap: b(7) };
            for (compact, folded) in [(false, false), (true, false), (true, true)] {
                let head = head(&has, compact, folded);
                let menu = if compact { menu(&has, folded) } else { Vec::new() };
                assert!(head.iter().all(|i| !menu.contains(i)), "{head:?} {menu:?}");
                for list in [&head, &menu] {
                    let at: Vec<usize> = list.iter().map(|i| HEAD_ORDER.iter().position(|o| o == i).expect("表にある")).collect();
                    assert!(at.windows(2).all(|w| w[0] < w[1]), "表の順: {list:?}");
                    assert!(list.windows(2).all(|w| w[0].group() <= w[1].group()), "群がまとまる: {list:?}");
                }
            }
        }
    }

    #[test]
    fn a_floating_window_keeps_dock_at_the_right_end_and_offers_no_split_or_second_dock() {
        let has = HeadHas { float: true, ..HeadHas::default() };
        assert_eq!(head(&has, false, false), [H::Level, H::Sidebar, H::Dock]);
        assert_eq!(head(&has, true, false), [H::More, H::Sidebar, H::Dock]);
        assert_eq!(menu(&has, true), [H::Level, H::Sidebar]);
    }
}
