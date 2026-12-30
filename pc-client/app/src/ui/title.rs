//! 会話の題を、画面に出す形にする（表示だけ。元の題＝サーバーの字は変えない）。
//! サーバーの題は、頭に状態の絵文字が並び（🟡❓🔄📌📷✅🔵 など）、終わりに「＠自」のような持ち主の略名が付く事がある。
//! 画面では状態の点と PC の名前で分かるので、題としては外して見せる。

/// 頭に付く絵文字・記号の字か（絵文字・ダイアグラム・飾り記号・異体字の選び・結合の印）。
fn is_mark(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF   // 絵文字・図形・記号（🟡🔄📌📷 など）
        | 0x2300..=0x23FF   // 技術記号（⏳⌛ など）
        | 0x25A0..=0x25FF   // 幾何学図形（◆●▲ など）
        | 0x2600..=0x27BF   // 雑多な記号・装飾記号（❓✅✓ など）
        | 0x2B00..=0x2BFF   // 矢印・記号（⭐ など）
        | 0xFE00..=0xFE0F   // 異体字の選び
        | 0x200D            // 結合子
        | 0x20E3            // 囲み
        | 0x3030 | 0x303D | 0x3297 | 0x3299
    )
}

/// 持ち主の略名として使う、漢字1字か。
fn is_kanji(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// 題の表示用の形: 頭の絵文字の列と空白を外し、終わりの「＠<漢字1字>」（半角の `@` も）を外す。
/// 外すと空になる題（絵文字だけ・略名だけ）は、元のまま返す。
pub fn display_title(raw: &str) -> String {
    let mut s = raw.trim_start_matches(|c: char| is_mark(c) || c.is_whitespace());
    let t = s.trim_end();
    let mut rev = t.chars().rev();
    if let (Some(k), Some(at)) = (rev.next(), rev.next()) {
        if is_kanji(k) && (at == '＠' || at == '@') {
            s = t[..t.len() - k.len_utf8() - at.len_utf8()].trim_end();
        }
    }
    if s.is_empty() { raw.to_owned() } else { s.to_owned() }
}

/// 一覧・頭・ウィンドウの題・転送の送り先などに出す名前: 利用者が付けた呼び名があればそれ・無ければ `display_title`。会話そのものの名前（`Session::title`）は変えない。
pub fn shown_title(s: &crate::model::Session) -> String {
    match s.alias.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => a.to_owned(),
        None => display_title(&s.title),
    }
}

/// 呼び名がある時だけ、乗せた時に出す「本当の名前」（元の題を `display_title` にした物）。
pub fn real_name_hover(s: &crate::model::Session) -> Option<String> {
    s.alias.as_deref().map(str::trim).filter(|a| !a.is_empty()).map(|_| pc_core::i18n::tf("alias.real_name", &[("name", &display_title(&s.title))]))
}

#[cfg(test)]
mod tests {
    fn sess(title: &str, alias: Option<&str>) -> crate::model::Session {
        crate::model::Session { id: "a".into(), pc_id: "p".into(), title: title.into(), ai: crate::model::AiKind::Claude, state: crate::model::SessionState::Done, preview: String::new(), last_ms: 0, model: None, effort: None, starred: false, online: true, presence: Default::default(), keepalive: Default::default(), alias: alias.map(str::to_owned), can_alias: true, meta: None }
    }

    /// 呼び名: あれば呼び名・無い／空白だけなら今までの題の表示・本当の名前は呼び名がある時だけ乗せた時に出す。
    #[test]
    fn a_display_name_replaces_the_shown_title_and_the_real_name_is_offered_only_then() {
        let plain = sess("🟡 経理の仕訳＠自", None);
        assert_eq!(shown_title(&plain), "経理の仕訳");
        assert_eq!(real_name_hover(&plain), None);
        let named = sess("🟡 経理の仕訳＠自", Some(" 月次の窓口 "));
        assert_eq!(shown_title(&named), "月次の窓口");
        assert!(real_name_hover(&named).unwrap().contains("経理の仕訳"));
        let blank = sess("題", Some("  "));
        assert_eq!((shown_title(&blank).as_str(), real_name_hover(&blank)), ("題", None));
    }

    use super::*;

    #[test]
    fn leading_emoji_runs_and_the_trailing_at_mark_are_removed() {
        assert_eq!(display_title("🟡❓ 経理の監査チャネル"), "経理の監査チャネル");
        assert_eq!(display_title("🔄📌 経理の監査チャネル"), "経理の監査チャネル");
        assert_eq!(display_title("📷🗼✅🔵 写真"), "写真");
        assert_eq!(display_title("🟡❓🔄📌📷🗼✅🔵組織・道具＠自"), "組織・道具");
        assert_eq!(display_title("写真@自"), "写真");
        assert_eq!(display_title("写真＠自"), "写真");
        assert_eq!(display_title("✅ 字幕起こしの動作確認"), "字幕起こしの動作確認");
        // 異体字の選び（❤️ のような2字組）も外れる
        assert_eq!(display_title("❤\u{FE0F} 手紙"), "手紙");
    }

    #[test]
    fn ordinary_titles_are_kept_as_they_are() {
        for t in ["見積書の様式を揃える", "AI連携ソフトの解析と計画", "(1/3)請求書の二重置きの止め", "Zabbix の通知を整理", "【重要】確認", "1. 始め方", "メール@自社の件"] {
            assert_eq!(display_title(t), t, "{t}");
        }
        // 途中の絵文字・「＠」の後ろが漢字1字でない物は触らない
        assert_eq!(display_title("途中の🗼はそのまま"), "途中の🗼はそのまま");
        assert_eq!(display_title("連絡＠自宅"), "連絡＠自宅");
        assert_eq!(display_title("a@b"), "a@b");
    }

    #[test]
    fn a_title_that_would_become_empty_is_kept() {
        assert_eq!(display_title("🟡❓"), "🟡❓");
        assert_eq!(display_title("＠自"), "＠自");
        assert_eq!(display_title(""), "");
        assert_eq!(display_title("  "), "  ");
    }
}
