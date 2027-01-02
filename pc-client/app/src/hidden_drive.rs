//! ウィンドウが見えない（最小化した・隠れた）間の回し方。
//!
//! eframe 0.38 は、見えないウィンドウでは `App::ui` を呼ばず `App::logic` だけを呼ぶ（外へ出したウィンドウが見えていれば `ui` も呼ぶ）。
//! サーバーの行・後で送る・通知の切り替え（`main.rs` の `drive`）を `ui` だけで回すと、最小化した間は全部止まる。
//! ここは「この回の `logic` で回すか」だけを決める: 見えない時で、直前の回に `ui` が回していなければ回す（2 回回さない）。
//! 裏のスレッドの `request_repaint` でも起きるが、時間切れ・後で送る用に `TICK` ごとにも起こす（CPU は使い続けない）。

use eframe::egui;
use std::time::Duration;

/// 見えない間に起こす間隔。
pub const TICK: Duration = Duration::from_millis(1000);

#[derive(Debug, Default)]
pub struct HiddenDrive {
    ui_ran: bool,
}

impl HiddenDrive {
    /// `ui` の側で回した（`ui` から `drive` を呼んだ後に）。
    pub fn drove_in_ui(&mut self) {
        self.ui_ran = true;
    }

    /// `logic` の側で回すべきか（`logic` の頭で 1 回）。
    pub fn drive_in_logic(&mut self, ctx: &egui::Context) -> bool {
        let ui_ran = std::mem::take(&mut self.ui_ran);
        let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
        if hidden {
            ctx.request_repaint_after(TICK);
        }
        hidden && !ui_ran
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(minimized: bool) -> egui::RawInput {
        let mut raw = egui::RawInput::default();
        let v = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
        v.minimized = Some(minimized);
        v.occluded = Some(false);
        raw
    }

    /// eframe と同じ呼び方: 見える回は 1 回の描きの中で `logic`→`ui`、見えない回は `run_logic`。`drive` の回数（logic の側, ui の側）を返す。
    fn pass(ctx: &egui::Context, gate: &mut HiddenDrive, minimized: bool, ui_runs: bool) -> (u32, u32) {
        let (mut by_logic, mut by_ui) = (0, 0);
        if ui_runs {
            let mut out = ctx.run_ui(input(minimized), |ui| {
                by_logic += u32::from(gate.drive_in_logic(ui.ctx()));
                by_ui += 1;
                gate.drove_in_ui();
            });
            out.textures_delta.clear(); // 描かない試験＝画像の差分は捨てる
        } else {
            let _ = ctx.run_logic(&input(minimized), |ctx| by_logic += u32::from(gate.drive_in_logic(ctx)));
        }
        (by_logic, by_ui)
    }

    #[test]
    fn drive_runs_once_per_pass_whether_or_not_the_window_is_seen() {
        let ctx = egui::Context::default();
        let mut g = HiddenDrive::default();
        for _ in 0..3 {
            assert_eq!(pass(&ctx, &mut g, false, true), (0, 1), "見えている間は ui の側だけ");
        }
        // 最小化: 切り替わりの 1 回目は直前に ui が回しているので休み、次から logic の側
        assert_eq!(pass(&ctx, &mut g, true, false), (0, 0));
        for _ in 0..3 {
            assert_eq!(pass(&ctx, &mut g, true, false), (1, 0));
        }
        assert_eq!(pass(&ctx, &mut g, false, true), (0, 1), "戻したら ui の側");
        // 外へ出したウィンドウが見えている最小化（eframe は ui も呼ぶ）: 2 回回さない
        assert_eq!(pass(&ctx, &mut g, true, true), (0, 1));
        assert_eq!(pass(&ctx, &mut g, true, true), (0, 1));
        // 起動から最小化: 最初の回から回る
        assert_eq!(pass(&egui::Context::default(), &mut HiddenDrive::default(), true, false), (1, 0));
    }

    #[test]
    fn hidden_passes_ask_to_be_woken_again_and_seen_ones_do_not() {
        let woken = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let ctx = egui::Context::default();
        let w = woken.clone();
        ctx.set_request_repaint_callback(move |i| w.lock().unwrap().push(i.delay));
        let mut g = HiddenDrive::default();
        for n in 0..4 {
            woken.lock().unwrap().clear();
            let _ = ctx.run_logic(&input(true), |ctx| {
                g.drive_in_logic(ctx);
            });
            // 最初の回は egui 自身の描き直しの頼みが混ざるので、2 回目から見る
            if n > 0 {
                assert_eq!(*woken.lock().unwrap(), vec![TICK], "見えない回のたびに次を頼む（{n} 回目）");
            }
        }
        woken.lock().unwrap().clear();
        let _ = ctx.run_logic(&input(false), |ctx| {
            g.drive_in_logic(ctx);
        });
        assert!(!woken.lock().unwrap().contains(&TICK));
    }

    /// 入り口（`main.rs`）がこの決め方で `logic` からも回している。
    #[test]
    fn the_app_drives_from_logic_while_hidden() {
        let main = include_str!("main.rs");
        let logic = main.split("fn logic(").nth(1).expect("main.rs に logic が無い").split("fn ui(").next().unwrap();
        assert!(logic.contains("drive_in_logic(ctx)") && logic.contains("self.drive(ctx, false)"), "{logic}");
        assert!(main.contains("drove_in_ui()"));
    }
}
