//! 画面に出す共通の言葉の表（Wa-Ai の画面の細かい不備の・#16・#25）。
//!
//! 許可の答え・エフォートの呼び名と値・接続の様子は、PC 版のどの画面でもこの表の字だけを使う（画面ごとに書かない）。
//! スマホの同じ表（Java の core）と**同じ字**にそろえる＝片方を替える時はもう片方も替える。
//! 字の決まりは UI の決まり の標準用語の対照表（造語・和語の言い換えは使わない）。
//! 字は `i18n` の表（キー `terms.*`）から今の言葉で引く（英語切り替え）。

use crate::i18n::t;

// ---------------------------------------------------------------- 許可の答え

/// 許可する（主のボタン）。
pub fn allow() -> &'static str {
    t("terms.allow")
}
/// 許可しない（ボタン・領収の頭）。
pub fn deny() -> &'static str {
    t("terms.deny")
}
/// 今回だけ許可。
pub fn once() -> &'static str {
    t("terms.once")
}
/// いつも許可。
pub fn always() -> &'static str {
    t("terms.always")
}
/// この会話の間だけ許可。
pub fn for_session() -> &'static str {
    t("terms.for_session")
}

/// 「この会話の間は許可」（ボタン・答えの1行）。
pub fn allow_for_session() -> String {
    t("terms.allow_for_session").to_owned()
}

/// 答えた後の領収の頭（許可した・この会話の間は許可した・拒否した）。
pub fn allowed() -> &'static str {
    t("terms.allowed")
}
pub fn allowed_for_session() -> &'static str {
    t("terms.allowed_for_session")
}
pub fn denied() -> &'static str {
    t("terms.denied")
}

// ---------------------------------------------------------------- エフォート

/// エフォートの呼び名（「強さ」とは書かない）。
pub fn effort() -> &'static str {
    t("terms.effort")
}

/// エフォートの値 → 画面の字（low 低・medium 中・high 高・xhigh 特高・max 最大。Codex の none・minimal も。知らない値はそのまま）。
pub fn effort_label(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "low" => t("terms.effort.low").into(),
        "medium" => t("terms.effort.medium").into(),
        "high" => t("terms.effort.high").into(),
        "xhigh" => t("terms.effort.xhigh").into(),
        "max" => t("terms.effort.max").into(),
        "minimal" => t("terms.effort.minimal").into(),
        "none" => t("terms.effort.none").into(),
        _ => value.trim().to_owned(),
    }
}

/// Claude のモデルの系統（値の頭）と画面の名前。
const FAMILIES: [(&str, &str); 4] = [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku"), ("fable", "Fable")];

/// モデルの値 → 画面の名前（claude-opus-5-5 → Opus 5.5・opus → Opus・知らない名前はそのまま）。スマホの `Model.modelName` と同じ決まり。
pub fn model_label(value: &str) -> String {
    let v = value.trim();
    for (key, name) in FAMILIES {
        if v == key || v == format!("claude-{key}") {
            return name.to_owned();
        }
        let Some(rest) = v.strip_prefix(&format!("claude-{key}-")) else { continue };
        // 版「5-5」「5」（後ろの日付 8 桁・[1m] は外す）
        let rest = rest.strip_suffix("[1m]").unwrap_or(rest);
        let parts: Vec<&str> = rest.split('-').collect();
        let small = |s: &&str| !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit());
        return match parts.as_slice() {
            [a, b, ..] if small(a) && small(b) => format!("{name} {a}.{b}"),
            [a, ..] if small(a) => format!("{name} {a}"),
            _ => name.to_owned(),
        };
    }
    v.to_owned()
}

// ---------------------------------------------------------------- 接続

/// PC のサーバーと接続している。
pub fn connected() -> &'static str {
    t("terms.connected")
}
/// 切れて、もう一度接続している途中。
pub fn reconnecting() -> &'static str {
    t("terms.reconnecting")
}
/// 接続できない（訳は呼び出し側が括弧で添える）。
pub fn cant_connect() -> &'static str {
    t("terms.cant_connect")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_words_match_the_phone_table() {
        // スマホの表（Java の core）と同じ字。替える時は両方
        assert_eq!([allow(), deny(), once(), always(), for_session()], ["許可", "拒否", "今回だけ", "いつも", "この会話の間"]);
        assert_eq!(allow_for_session(), "この会話の間は許可");
        assert_eq!([allowed(), allowed_for_session(), denied()], ["許可しました", "この会話の間は許可しました", "拒否しました"]);
        assert_eq!(effort(), "エフォート");
        assert_eq!([connected(), reconnecting(), cant_connect()], ["接続済み", "再接続中", "接続できません"]);
    }

    #[test]
    fn the_english_words_are_the_usual_ones() {
        crate::i18n::with_lang(crate::i18n::Lang::En, || {
            assert_eq!([allow(), deny(), once(), always()], ["Allow", "Deny", "Just once", "Always"]);
            assert_eq!(allow_for_session(), "Allow for this chat");
            assert_eq!(effort(), "Effort");
            assert_eq!(effort_label("xhigh"), "Extra high");
            assert_eq!(effort_label("turbo"), "turbo", "知らない値はそのまま");
            assert_eq!([connected(), reconnecting(), cant_connect()], ["Connected", "Reconnecting", "Can't connect"]);
        });
    }

    #[test]
    fn effort_values_read_as_low_to_max() {
        let got: Vec<String> = ["low", "medium", "high", "xhigh", "max"].iter().map(|v| effort_label(v)).collect();
        assert_eq!(got, ["低", "中", "高", "特高", "最大"]);
        assert_eq!(effort_label(" High "), "高");
        assert_eq!(effort_label("minimal"), "最小");
        assert_eq!(effort_label("none"), "なし");
        assert_eq!(effort_label("turbo"), "turbo", "知らない値はそのまま");
    }

    #[test]
    fn model_names_start_with_a_capital() {
        assert_eq!(model_label("opus"), "Opus");
        assert_eq!(model_label("sonnet"), "Sonnet");
        assert_eq!(model_label("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_label("claude-sonnet-4-5-20250929"), "Sonnet 4.5");
        assert_eq!(model_label("claude-fable-5-2[1m]"), "Fable 5.2");
        assert_eq!(model_label("claude-haiku-4"), "Haiku 4");
        assert_eq!(model_label("gpt-5-codex"), "gpt-5-codex", "知らない名前はそのまま");
    }
}
