//! 指（タッチ画面・ペン）とマウスの見分け。
//!
//! egui は指の事象を一度でも受けると「タッチの画面」と覚えたまま戻さない。覚えた後は、字の上を押して引いても選べず（ダブルクリックが要る・スクロールになる）、
//! 画面のボタンもずっと指の大きさ（44）になる。ここでは指の事象を egui へ渡さず（押す・引くは、egui-winit がマウスと同じ事象も一緒に作る）、
//! 「今、指で操作しているか」だけを自分で持つ: 指が来たら指・マウスが動いたら（指から 1 秒より後）マウスに戻る。
//! 指の間は画面の側で、字の選びを切って引くとスクロール（`ui::show_in`・`Skin::touch_area`）・長押しは右クリックと同じ。

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, TouchId, TouchPhase};

/// 指の操作の後、この秒の間はマウスの事象が来てもマウスに戻さない（Windows が指の位置へカーソルを動かす分）。
const TOUCH_HOLD_S: f64 = 1.0;
/// 長押し（右クリックと同じ）とみなす秒。egui の「押して離す」の上限（0.8 秒）より長くする＝左の押しと二重にならない。
const LONG_PRESS_S: f64 = 0.85;
/// 長押しの間に動いてよい距離（点）。
const LONG_PRESS_MOVE: f32 = 6.0;

#[derive(Default)]
pub struct TouchInput {
    /// 今、指で操作している。
    on: bool,
    last_touch: f64,
    /// 長押しの候補（指の番号・置いた所・置いた時刻）。
    press: Option<(TouchId, Pos2, f64)>,
}

impl TouchInput {
    /// 1 回だけ入れる（同じ型は 2 度入らない）。ウィンドウを作る時と、画面を描く頭（試験の道）の両方から呼ぶ。
    pub fn install(ctx: &egui::Context) {
        ctx.add_plugin(TouchInput::default());
    }

    pub fn is_touch(ctx: &egui::Context) -> bool {
        ctx.with_plugin(|t: &mut TouchInput| t.on).unwrap_or(false)
    }
}

impl egui::Plugin for TouchInput {
    fn debug_name(&self) -> &'static str {
        "tact_touch_input"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let mut touched = false;
        let mut long_press = None;
        input.events.retain(|e| {
            let Event::Touch { id, phase, pos, .. } = e else { return true };
            touched = true;
            match phase {
                // 2 本目の指が来たら長押しではない
                TouchPhase::Start => self.press = if self.press.is_none() { Some((*id, *pos, now)) } else { None },
                TouchPhase::Move => {
                    if self.press.is_some_and(|(p, at, _)| p == *id && at.distance(*pos) > LONG_PRESS_MOVE) {
                        self.press = None;
                    }
                }
                TouchPhase::End => {
                    if let Some((p, at, since)) = self.press.take() {
                        if p == *id && at.distance(*pos) <= LONG_PRESS_MOVE && now - since >= LONG_PRESS_S {
                            long_press = Some(*pos);
                        }
                    }
                }
                TouchPhase::Cancel => self.press = None,
            }
            false
        });
        if touched {
            self.on = true;
            self.last_touch = now;
        } else if self.on
            && now - self.last_touch > TOUCH_HOLD_S
            && input.events.iter().any(|e| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_) | Event::MouseWheel { .. } | Event::PointerButton { .. }))
        {
            self.on = false;
        }
        if let Some(pos) = long_press {
            // 指が離れた知らせ（PointerGone）が先に届くと、右クリックがどこにも当たらない
            input.events.retain(|e| !matches!(e, Event::PointerGone));
            for pressed in [true, false] {
                input.events.push(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            }
        }
    }
}
