//! 折りたたみ（長い文・道具の束・考えた内容・自分の長い発言）を開閉した時の、見ている位置の守り。
//!
//! 開いた時は、押した塊の上端を画面の同じ所に置く＝下へ伸びて、上は動かない（前は一番下を追う「追従」が入ったままで、下端が動かず上へ伸びた）。
//! 閉じた時も、押した塊の上端を同じ所に置く（上端が画面の上へ出ていれば、画面の上端へ寄せる＝別の所へ飛ばさない）。
//! 決め方は描きから離した純関数（`anchor_offset`）。描きの側は、押した瞬間に追従を切り、押した塊の上端の画面での位置を控え、次のコマで置く。

/// 開閉した塊の上端（流れの中の位置）と、押した時のその上端の画面での位置（流れの上端から・負＝画面の上へ出ている）から、次のコマに置くスクロール量を返す。
/// `opening` は開いた（true）か閉じた（false）か。`max_off` は置ける一番下のスクロール量（超えたら端に収める）。
pub fn anchor_offset(item_top: f32, screen_y: f32, opening: bool, max_off: f32) -> f32 {
    // 開く: 押した時と同じ所（上端が画面の上へ出ている長い文でも、読んでいる所を動かさない）。閉じる: 上端が出ていれば画面の上端へ
    let sy = if opening { screen_y } else { screen_y.max(0.0) };
    (item_top - sy).clamp(0.0, max_off.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_keeps_the_top_of_the_item_where_it_was_so_only_what_is_below_moves() {
        // 流れの 1000 の所にある塊を、画面の上から 300 の所で開く → スクロールは 700 のまま（上端が 300 の所に残る）
        assert_eq!(anchor_offset(1000.0, 300.0, true, 5000.0), 700.0);
        // 上端が画面の上へ出ている（長い文を途中まで読んで押した）時も、動かさない
        assert_eq!(anchor_offset(1000.0, -250.0, true, 5000.0), 1250.0);
    }

    #[test]
    fn closing_keeps_the_top_where_it_was_and_brings_an_off_screen_top_to_the_screen_top() {
        assert_eq!(anchor_offset(1000.0, 300.0, false, 5000.0), 700.0);
        // 上端が画面の上へ出ていた長い文を閉じた: 閉じた塊の頭が画面の上端に来る（読んでいた文の所に居る）
        assert_eq!(anchor_offset(1000.0, -250.0, false, 5000.0), 1000.0);
    }

    #[test]
    fn the_result_stays_inside_the_scrollable_range() {
        assert_eq!(anchor_offset(100.0, 300.0, true, 5000.0), 0.0, "上端が流れの頭に近い時は 0");
        assert_eq!(anchor_offset(9000.0, 100.0, false, 4000.0), 4000.0, "閉じて短くなり、置ける一番下を越える時は端に収める");
        assert_eq!(anchor_offset(500.0, 0.0, true, -10.0), 0.0, "内容が欄より短い時は 0");
    }
}
