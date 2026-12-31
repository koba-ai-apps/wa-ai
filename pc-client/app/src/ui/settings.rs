//! 設定画面（真ん中の全面に出る）。作りは UI の決まり の「設定（⚙）の人間工学 7本柱」に従う。
//! - 見出しは太字（14）→ 主ラベル（16）→ 補足（14・薄い色）の3段。カード内の行は区切り線で分ける。
//! - ON/OFF は**ピル型スイッチ＋行全体を押せる**。2〜3択は**窪み枠のセグメント選択**。押せる所は今の高さ（マウス 34・タッチ 44）以上。
//! - 開くのは右上の「設定」（⚙）か Ctrl+,・閉じるのは「戻る」か Ctrl+, か Esc（左の一覧は出たまま）。削除は2回押し（1回目で「もう一度押すと削除」・3秒で戻る）。
//! - カードの列は最大幅 640 で中央に置く（左のラベルと右のスイッチが離れすぎない）。
//! 値は `UiState` に置く（保存は `ui/mod.rs` の `sync_settings`）。ここは描いて、押された値を書き換えるだけ。

use super::order::{self, Choice, Confirm};
use super::skin::{BtnRole, Edge, Icon, Skin, TextSizes, small_line};
use super::{ConvWidth, DetailLevel, FontList, FontSlot, UiState, WIDE_COLUMN, zoom_step};
use crate::fonts::FontEntry;
use crate::model::*;
use crate::settings_store::{FONT_SIZE_DEFAULT, FONT_SIZE_MAX, FONT_SIZE_MIN, SIZE_PCT_DEFAULT, SIZE_PCT_MAX, SIZE_PCT_MIN, ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN};
use eframe::egui::{self, Align2, Color32, CornerRadius, Frame, RichText, Sense, Stroke, TextEdit, Vec2};
use pc_core::i18n::{t, tf};

/// 設定のカードの列の最大幅（点）。
pub(super) const COLUMN_MAX: f32 = 640.0;
const PAD: f32 = 14.0;
const DELETE_CONFIRM_SECS: f64 = 3.0;
/// 確認に変わってから、次の1回を受けるまでの秒数（連打で2回押しを素通りしない・UI の決まり の 0.4 秒）。
const DELETE_GUARD_SECS: f64 = 0.4;

/// 設定の段（見た目・表示・画面共有・入力・通知・起動・つないでいる PC・台の自動登録・このアプリ）。
fn sections(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    appearance(ui, skin, st);
    display(ui, skin, model, st);
    screen_share(ui, skin, st);
    keys(ui, skin, st);
    notifications(ui, skin, st);
    startup(ui, skin, st);
    pcs(ui, skin, model, st);
    super::connect::groups(ui, skin, model, st, false);
    enroll(ui, skin, st);
    about(ui, skin, st);
    ui.add_space(skin.sp(12.0));
}

/// 設定の中身（見出し＋カード）。真ん中の全面に、最大幅 `COLUMN_MAX` の列を中央に置く。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    // PC の呼び名を書き換えている間の Esc は、書き換えの取り消しだけ（設定は閉じない）
    if st.pc_rename.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.settings_open = false;
    }
    // スキンを替えると画面の組みが替わる（ウィンドウ型とそれ以外でスクロールの覚えが別）＝替えた次のコマは、前のコマの位置へ合わせる
    let drawn = st.skin.clone();
    let mut area = skin.vscroll().auto_shrink([false, false]);
    if let Some((_, y)) = st.settings_seen.as_ref().filter(|(s, _)| *s != drawn) {
        area = area.vertical_scroll_offset(*y);
    }
    if skin.windowed() {
        let mut back = false;
        skin.window_with_bar(
            ui,
            |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    back = skin.icon_text_btn(ui, true, Icon::Back, t("common.back"), BtnRole::Normal, false).clicked();
                    ui.add_space(skin.sp(8.0));
                    skin.page_title(ui, t("conv.settings"));
                });
            },
            |ui| {
                let out = skin.scroll(ui, area, |ui| {
                    let avail = ui.available_width();
                    let w = avail.min(COLUMN_MAX);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((avail - w) / 2.0).max(0.0));
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            sections(ui, skin, model, st);
                        });
                    });
                });
                st.settings_seen = Some((drawn, out.state.clamped_offset().y));
            },
        );
        if back {
            st.settings_open = false;
        }
        return;
    }
    // ウィンドウでないスキン: 「戻る」＋見出しは上の固定の帯（スクロールしても消えない）・その下のカードだけスクロールする（T3・Orca と同じ）
    let mut back = false;
    let avail = ui.available_width();
    let w = avail.min(COLUMN_MAX);
    let side = ((avail - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(w);
            // 見出しがタイトルバーのスキンは、左の一覧に「戻る」が無いので、見出しの左に「戻る」を置く
            skin.title_strip(ui, |ui| {
                ui.horizontal(|ui| {
                    back = skin.icon_text_btn(ui, true, Icon::Back, t("common.back"), BtnRole::Normal, false).clicked();
                    ui.add_space(skin.sp(8.0));
                    skin.page_title(ui, t("conv.settings"));
                });
            });
        });
    });
    ui.add_space(skin.sp(6.0));
    let out = skin.scroll(ui, area, |ui| {
        let avail = ui.available_width();
        let w = avail.min(COLUMN_MAX);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((avail - w) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(w);
                sections(ui, skin, model, st);
            });
        });
    });
    st.settings_seen = Some((drawn, out.state.clamped_offset().y));
    if back {
        st.settings_open = false;
    }
}

// ---------------------------------------------------------------- 各カード

fn appearance(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    // 並びはスキン → 画面の明るさ → 言葉
    group(ui, skin, t("set.appearance"), |ui| {
        block(ui, skin, |ui| {
            label(ui, skin, t("set.skin"));
            // 同梱のスキンの名前は今の言葉で（足したスキンは自分の名前のまま）
            let owned: Vec<String> = st.skins.entries().iter().map(|e| pc_core::i18n::lookup(&format!("skin.{}", e.id.key())).map_or_else(|| e.label.clone(), str::to_owned)).collect();
            let names: Vec<&str> = owned.iter().map(String::as_str).collect();
            let cur = st.skins.position(&st.skin).unwrap_or(0);
            if let Some(i) = segmented(ui, skin, &names, cur) {
                st.skin = st.skins.entries()[i].id.clone();
            }
            // 足したスキンのうち読めなかった物（飛ばして既定で動いている）
            for s in &st.skins.skipped {
                ui.add_space(skin.sp(6.0));
                ui.add(egui::Label::new(RichText::new(tf("set.skin_skipped", &[("file", &(s.file).to_string()), ("reason", &(s.reason).to_string())])).small().color(skin.danger)).wrap());
            }
        });
        divider(ui, skin);
        block(ui, skin, |ui| {
            label(ui, skin, t("set.brightness"));
            if let Some(i) = segmented(ui, skin, &[t("set.light"), t("set.dark")], if st.dark { 1 } else { 0 }) {
                st.dark = i == 1;
            }
        });
        divider(ui, skin);
        language_block(ui, skin, st);
    });
}

/// 「表示」のまとまり: 本文の字・等幅の字・字の大きさ・拡大率・会話の幅・会話の表示レベル・表示する CLI の会話・ターミナルの配色・見本。
fn display(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    group(ui, skin, t("set.display"), |ui| {
        typeface_block(ui, skin, st);
        divider(ui, skin);
        weight_block(ui, skin, st);
        divider(ui, skin);
        font_block(ui, skin, st, FontSlot::Body);
        divider(ui, skin);
        font_block(ui, skin, st, FontSlot::Mono);
        divider(ui, skin);
        size_block(ui, skin, st);
        divider(ui, skin);
        zoom_block(ui, skin, st);
        divider(ui, skin);
        width_block(ui, skin, st);
        divider(ui, skin);
        detail_block(ui, skin, st);
        divider(ui, skin);
        cli_all_block(ui, skin, model, st);
        divider(ui, skin);
        term_theme_block(ui, skin, st);
        divider(ui, skin);
        sample_block(ui, skin);
    });
}

/// 「画面共有」のまとまり: 字の入力（相手の PC かこの PC の日本語入力）・Windows のキー・操作が無い時に一時停止するまでの時間。選ぶとすぐ効き、この PC に残る。
fn screen_share(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    use crate::settings_store::SCREEN_IDLE_MINUTES;
    group(ui, skin, t("set.screen"), |ui| {
        block(ui, skin, |ui| {
            label(ui, skin, t("set.screen_typing"));
            // 字が長いので 1 つずつ縦に並べる（横に 2 つだと語の途中で折れる）
            for (name, remote) in [(t("set.screen_typing_remote"), true), (t("set.screen_typing_local"), false)] {
                let selected = if st.screen_type_remote == remote { 0 } else { usize::MAX };
                if segmented(ui, skin, &[name], selected).is_some() {
                    st.screen_type_remote = remote;
                }
            }
            ui.add_space(skin.sp(6.0));
            hint(ui, skin, t("set.screen_typing_note"));
        });
        divider(ui, skin);
        block(ui, skin, |ui| {
            use crate::rawkeys::WinKeys;
            label(ui, skin, t("set.screen_winkeys"));
            let names = [t("set.screen_winkeys_always"), t("set.screen_winkeys_fullscreen"), t("set.screen_winkeys_never")];
            let cur = WinKeys::ALL.iter().position(|w| *w == st.screen_win_keys).unwrap_or(0);
            if let Some(i) = segmented(ui, skin, &names, cur) {
                st.screen_win_keys = WinKeys::ALL[i];
            }
        });
        divider(ui, skin);
        block(ui, skin, |ui| {
            label(ui, skin, t("set.screen_idle"));
            // `SCREEN_IDLE_MINUTES` の順
            let names = [t("set.screen_idle_5"), t("set.screen_idle_10"), t("set.screen_idle_30"), t("set.screen_idle_60"), t("set.screen_idle_never")];
            let cur = SCREEN_IDLE_MINUTES.iter().position(|m| *m == st.screen_idle_min).unwrap_or(1);
            if let Some(i) = segmented(ui, skin, &names, cur) {
                st.screen_idle_min = SCREEN_IDLE_MINUTES[i];
            }
            ui.add_space(skin.sp(6.0));
            hint(ui, skin, t("set.screen_idle_note"));
        });
    });
}

/// 言葉（端末に合わせる・日本語・English）。選ぶとすぐ全部の画面の字が替わり、この PC に残る（スマホとは別々）。
fn language_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    use pc_core::i18n::Pref;
    block(ui, skin, |ui| {
        label(ui, skin, t("lang.title"));
        let names = [t("lang.system"), t("lang.ja"), t("lang.en")];
        let cur = Pref::ALL.iter().position(|p| *p == st.lang_pref).unwrap_or(0);
        if let Some(i) = segmented(ui, skin, &names, cur) {
            st.lang_pref = Pref::ALL[i];
        }
        ui.add_space(skin.sp(6.0));
        hint(ui, skin, t("lang.note"));
    });
}

/// 書体（標準・教科書体・楷書寄り・UD デジタル 教科書体〔入っていれば〕・選んだファイル）。選ぶと次の1コマで全部の画面の本文の字が替わり、無い字は標準の字が出す。
fn typeface_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    use crate::fonts::Typeface;
    block(ui, skin, |ui| {
        label(ui, skin, t("face.title"));
        hint(ui, skin, t("face.per_skin"));
        ui.add_space(skin.sp(4.0));
        // 並び: 標準・教科書体・楷書寄り・（UD デジタル 教科書体）・（選んだファイル）
        let mut opts: Vec<(Typeface, String)> = vec![(Typeface::Standard, t("face.standard").to_owned()), (Typeface::Klee, t("face.klee").to_owned()), (Typeface::Kaisei, t("face.kaisei").to_owned())];
        if st.ud_available {
            opts.push((Typeface::Ud, t("face.ud").to_owned()));
        }
        let now = Typeface::from_key(&st.typeface);
        if let Typeface::File(name) = &now {
            let shown = st.typeface_name.clone().unwrap_or_else(|| name.clone());
            opts.push((now.clone(), tf("face.file_named", &[("name", &shown)])));
        }
        let names: Vec<&str> = opts.iter().map(|(_, n)| n.as_str()).collect();
        let cur = opts.iter().position(|(k, _)| *k == now).unwrap_or(0);
        if let Some(i) = segmented(ui, skin, &names, cur) {
            st.pick_typeface(&opts[i].0.key());
        }
        ui.add_space(skin.sp(6.0));
        hint(ui, skin, t("face.note"));
        if let Some(note) = st.typeface_note.clone() {
            ui.add(egui::Label::new(RichText::new(note).small().color(skin.danger)).wrap());
        }
        ui.add_space(skin.sp(4.0));
        if skin.btn(ui, true, t("face.file"), BtnRole::Normal).clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title(t("face.file_pick_title")).add_filter(t("face.file_ext"), &["ttf", "otf", "ttc", "otc"]).pick_file() {
                st.set_typeface_file(&p);
            }
        }
        ui.add_space(skin.sp(2.0));
        hint(ui, skin, t("face.file_note"));
    });
}

/// 会話の幅（字の列の上限）: 標準（スキンの上限）・広い（約 1150pt）・全幅（上限なし）。選ぶとすぐ会話の字の折り返しが変わる。
fn width_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.chat_width"));
        let names: Vec<&str> = ConvWidth::ALL.iter().map(|w| w.label()).collect();
        let cur = ConvWidth::ALL.iter().position(|w| *w == st.conv_width).unwrap_or(0);
        if let Some(i) = segmented(ui, skin, &names, cur) {
            st.conv_width = ConvWidth::ALL[i];
        }
        ui.add_space(skin.sp(6.0));
        let note = match st.conv_width {
            ConvWidth::Standard => tf("set.width_note_std", &[("w", &format!("{:.0}", skin.msg_max_width))]),
            ConvWidth::Wide => tf("set.width_note_wide", &[("w", &format!("{WIDE_COLUMN:.0}"))]),
            ConvWidth::Full => t("set.width_note_full").to_owned(),
        };
        hint(ui, skin, &note);
    });
}

/// 会話の表示レベル: 普通（続いた道具は「道具 N 件」の1行）・全部（道具の中身まで開く）。会話の頭のボタンと Ctrl+O でも替わる。
fn detail_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.detail_level"));
        let names: Vec<&str> = DetailLevel::ALL.iter().map(|l| l.label()).collect();
        let cur = DetailLevel::ALL.iter().position(|l| *l == st.detail_level).unwrap_or(0);
        if let Some(i) = segmented(ui, skin, &names, cur) {
            st.detail_level = DetailLevel::ALL[i];
        }
        ui.add_space(skin.sp(6.0));
        hint(ui, skin, t("set.detail_note"));
    });
}

/// 左の一覧に出す CLI の会話: 動いている会話だけ（既定）・1 日・3 日・7 日・30 日以内。選びは接続ごとにサーバーへ言う（`cliall`）。
/// サーバーが選べると言わない間（古いサーバー）は薄くして選べない（送ると接続が切れる）。選びは設定に残り、サーバーが新しくなれば効く。
fn cli_all_labels() -> [&'static str; 5] {
    [t("set.cli_0"), t("set.cli_1"), t("set.cli_3"), t("set.cli_7"), t("set.cli_30")]
}

fn cli_all_block(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let usable = model.caps.can_cli_all;
    block(ui, skin, |ui| {
        label(ui, skin, t("set.cli_chats"));
        let cur = pc_core::proto::CLI_ALL_DAYS.iter().position(|d| *d == st.cli_all_days).unwrap_or(0);
        ui.add_enabled_ui(usable, |ui| {
            if let Some(i) = segmented(ui, skin, &cli_all_labels(), cur) {
                st.cli_all_days = pc_core::proto::CLI_ALL_DAYS[i];
            }
        })
        .response
        .on_disabled_hover_text(t("list.needs_new_server"));
        ui.add_space(skin.sp(6.0));
        let note = if !usable {
            t("set.server_new_note").to_owned()
        } else if st.cli_all_days == 0 {
            t("set.cli_note_0").to_owned()
        } else {
            tf("set.cli_note_n", &[("n", &(st.cli_all_days).to_string())])
        };
        hint(ui, skin, &note);
    });
}

/// ターミナルの配色（背景と文字の色の組）。16 色の色合いも組に合わせて替わる。選ぶとすぐ効き、この PC に残る。
fn term_theme_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    use pc_core::screen::THEMES;
    block(ui, skin, |ui| {
        label(ui, skin, t("set.term_theme"));
        let names: Vec<&str> = THEMES.iter().map(|th| theme_label(th)).collect();
        let cur = THEMES.iter().position(|t| t.key == st.term_theme).unwrap_or(0);
        if let Some(i) = segmented(ui, skin, &names, cur) {
            st.term_theme = THEMES[i].key;
        }
        ui.add_space(skin.sp(6.0));
        hint(ui, skin, t("set.term_theme_note"));
    });
}

/// ターミナルの配色の名前（表にあれば今の言葉・無ければ配色の元の名前）。
fn theme_label(th: &pc_core::screen::Theme) -> &'static str {
    pc_core::i18n::lookup(&format!("theme.{}", th.key)).unwrap_or(th.label)
}

/// 字を選ぶ1つ分（今の字の名前・「変更」を押すと、その下に検索欄と一覧が開く）。
fn font_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, slot: FontSlot) {
    let (title, change) = match slot {
        FontSlot::Body => (t("set.body_font"), t("set.body_font_change")),
        FontSlot::Mono => (t("set.mono_font"), t("set.mono_font_change")),
    };
    block(ui, skin, |ui| {
        label(ui, skin, title);
        let now = st.font_label(slot);
        hint(ui, skin, &tf("set.font_now", &[("now", &(now).to_string())]));
        let note = match slot {
            FontSlot::Body => st.font_notes.0.clone(),
            FontSlot::Mono => st.font_notes.1.clone(),
        };
        if let Some(note) = note {
            ui.add(egui::Label::new(RichText::new(note).small().color(skin.danger)).wrap());
        }
        ui.add_space(skin.sp(4.0));
        let open = st.font_picker == Some(slot);
        if skin.btn(ui, true, if open { t("set.close") } else { change }, BtnRole::Normal).clicked() {
            if open {
                st.font_picker = None;
            } else {
                st.font_picker = Some(slot);
                st.font_query.clear();
                st.start_font_list(&ui.ctx().clone());
            }
        }
        if open {
            ui.add_space(skin.sp(6.0));
            font_picker(ui, skin, st, slot);
        }
    });
}

/// 字を選ぶ欄（名前で検索・先頭に「既定」・名前順の一覧）。選んだら閉じて、次の1コマで字を読み直す。
fn font_picker(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, slot: FontSlot) {
    let mono = slot == FontSlot::Mono;
    skin.touch(ui, |ui| {
        skin.text_field(ui, true, TextEdit::singleline(&mut st.font_query).id_salt(("font_query", mono)).hint_text(t("set.font_search")).desired_width(f32::INFINITY).align(Align2::LEFT_CENTER));
    });
    ui.add_space(skin.sp(4.0));
    let (cur, default_name) = match slot {
        FontSlot::Body => (st.font_body.clone(), st.font_default_names.0.clone()),
        FontSlot::Mono => (st.font_mono.clone(), st.font_default_names.1.clone()),
    };
    let query = st.font_query.clone();
    let mut picked: Option<String> = None;
    // 先頭は動かない「既定」の行
    let default_label = tf("set.font_default", &[("default_name", &(default_name).to_string())]);
    // 行は横いっぱいが押せる（字の上だけでなく、行のどこを押しても選べる）
    let full = egui::Layout::top_down_justified(egui::Align::LEFT);
    if ui.with_layout(full, |ui| skin.select_row(ui, true, cur.is_empty(), &default_label)).inner.clicked() {
        picked = Some(String::new());
    }
    match &st.font_list {
        FontList::Ready(list) => {
            let rows: Vec<&FontEntry> = list.iter().filter(|e| e.matches(&query)).collect();
            skin.show_framed(ui, skin.sunken_frame().inner_margin(skin.margin_xy(8.0, 4.0)), Edge::Sunken, |ui| {
                ui.set_width(ui.available_width());
                if rows.is_empty() {
                    ui.label(RichText::new(t("set.no_fonts")).small().color(skin.text_faint));
                    return;
                }
                skin.scroll_rows(ui, egui::ScrollArea::vertical().id_salt(("font_rows", mono)).max_height(264.0).auto_shrink([false, true]), skin.hit(), rows.len(), |ui, range| {
                    ui.with_layout(full, |ui| {
                        for e in &rows[range] {
                            if skin.select_row(ui, true, cur == e.key, &e.name).clicked() {
                                picked = Some(e.key.clone());
                            }
                        }
                    });
                });
            });
            let n = if query.trim().is_empty() { tf("set.fonts_count", &[("n", &(list.len()).to_string())]) } else { tf("set.fonts_found", &[("n", &(rows.len()).to_string()), ("total", &(list.len()).to_string())]) };
            ui.add_space(skin.sp(2.0));
            hint(ui, skin, &n);
        }
        _ => {
            ui.add_space(skin.sp(4.0));
            hint(ui, skin, t("set.fonts_loading"));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    if let Some(key) = picked {
        st.pick_font(slot, &key);
        st.font_picker = None;
    }
}

/// 字の大きさ: 本文・見出し・小さい字・ボタンの字・コードとターミナルの字を、それぞれスライドで（80〜150％）。
/// 本文は 16 点の％（点にそろえる）・ほかは本文に合わせた今までの大きさの％。動かすと、すぐ下の見本とアプリ全体が変わる。「元に戻す」で全部 100％。
fn size_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.font_size"));
        let mut body = (st.font_size as f32 * 100.0 / FONT_SIZE_DEFAULT as f32).round() as u32;
        let before = body;
        pct_slider(ui, skin, t("set.size_body"), &mut body);
        if body != before {
            st.font_size = ((FONT_SIZE_DEFAULT as f32 * body as f32 / 100.0).round() as u32).clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        }
        pct_slider(ui, skin, t("set.size_heading"), &mut st.size_heading);
        pct_slider(ui, skin, t("set.size_small"), &mut st.size_small);
        pct_slider(ui, skin, t("set.size_button"), &mut st.size_button);
        pct_slider(ui, skin, t("set.size_code"), &mut st.size_code);
        let sizes = st.text_sizes();
        ui.add_space(skin.sp(6.0));
        hint(ui, skin, &tf("set.size_note", &[("body", &sizes.body.to_string()), ("small", &sizes.small.to_string()), ("heading", &sizes.heading.to_string()), ("button", &sizes.button.to_string()), ("code", &sizes.code.to_string()), ("FONT_SIZE_DEFAULT", &FONT_SIZE_DEFAULT.to_string())]));
        if sizes.small < TextSizes::DEFAULT.small {
            ui.add(egui::Label::new(RichText::new(t("set.font_size_small_warn")).small().color(skin.st_attn)).wrap());
        }
        let changed = (st.font_size, st.size_heading, st.size_small, st.size_button, st.size_code) != (FONT_SIZE_DEFAULT, SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT);
        ui.add_space(skin.sp(4.0));
        if skin.btn(ui, changed, t("set.size_reset"), BtnRole::Normal).clicked() {
            st.reset_text_sizes();
        }
        ui.add_space(skin.sp(6.0));
        sample_inner(ui, skin);
    });
}

/// 字の大きさのスライド 1 本（80〜150％・名前は読み上げにも出す）。
fn pct_slider(ui: &mut egui::Ui, skin: &Skin, name: &str, v: &mut u32) {
    skin.touch(ui, |ui| {
        ui.add(egui::Slider::new(v, SIZE_PCT_MIN..=SIZE_PCT_MAX).suffix("%").text(name));
    });
}

/// 字の太さ（以前の版で 6 段）: 標準〜太い。段 3 以上は、書体に太い字（Klee One は SemiBold・Windows の標準・UD デジタル 教科書体は太字）があれば使う。
/// 楷書寄り（Kaisei Opti）と選んだファイルには太い字が無いので、そのまま（注意書きで言う）。
fn weight_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.weight"));
        skin.touch(ui, |ui| {
            let mut w = st.font_weight.min(crate::weight::MAX);
            let r = ui.add(egui::Slider::new(&mut w, 0..=crate::weight::MAX).show_value(false).step_by(1.0).text(t("set.weight_slider")));
            if r.changed() {
                st.font_weight = w;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("set.weight_normal")).small().color(skin.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(t("set.weight_bold")).small().color(skin.text_muted)));
            });
        });
        ui.add_space(skin.sp(4.0));
        hint(ui, skin, t("set.weight_note"));
    });
}

/// 拡大率（画面全体）。Ctrl＋＋／Ctrl＋−／Ctrl＋0 でも変わる。
fn zoom_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.zoom"));
        // 3つのボタンは同じ形（いちばん長い字に合わせた幅・同じ高さ）・間の値の欄も同じ高さ
        let reset = tf("set.zoom_reset", &[("ZOOM_DEFAULT", &(ZOOM_DEFAULT).to_string())]);
        let font = egui::TextStyle::Button.resolve(ui.style());
        let btn_w = [t("set.zoom_out"), t("set.zoom_in"), reset.as_str()].iter().map(|t| ui.painter().layout_no_wrap((*t).to_owned(), font.clone(), Color32::PLACEHOLDER).size().x).fold(0.0, f32::max) + 2.0 * ui.spacing().button_padding.x + 14.0;
        ui.horizontal_wrapped(|ui| {
            if skin.btn_sized(ui, st.zoom > ZOOM_MIN, t("set.zoom_out"), BtnRole::Normal, btn_w).clicked() {
                st.zoom = zoom_step(st.zoom, false);
            }
            let value = format!("{}%", st.zoom);
            let galley = ui.painter().layout_no_wrap(value.clone(), font.clone(), skin.text_main);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x.max(48.0) + 16.0, skin.hit()), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, value.clone()));
            ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min, galley, skin.text_main);
            if skin.btn_sized(ui, st.zoom < ZOOM_MAX, t("set.zoom_in"), BtnRole::Normal, btn_w).clicked() {
                st.zoom = zoom_step(st.zoom, true);
            }
            if skin.btn_sized(ui, st.zoom != ZOOM_DEFAULT, reset.as_str(), BtnRole::Normal, btn_w).clicked() {
                st.zoom = ZOOM_DEFAULT;
            }
        });
        ui.add_space(skin.sp(4.0));
        hint(ui, skin, &tf("set.zoom_note", &[("ZOOM_MIN", &(ZOOM_MIN).to_string()), ("ZOOM_MAX", &(ZOOM_MAX).to_string()), ("ZOOM_DEFAULT", &(ZOOM_DEFAULT).to_string())]));
    });
}

/// 今の設定での見本（見出し・本文の日本語と英字・小さい字・ボタンの字・等幅のコード）。
fn sample_block(ui: &mut egui::Ui, skin: &Skin) {
    block(ui, skin, |ui| {
        label(ui, skin, t("set.sample"));
        sample_inner(ui, skin);
    });
}

/// 見本の枠（字の大きさのスライドのすぐ下にも同じ物を出す＝動かすとその場で変わるのが見える）。
fn sample_inner(ui: &mut egui::Ui, skin: &Skin) {
    skin.show_framed(ui, skin.sunken_frame(), Edge::Sunken, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = skin.sp(4.0);
        ui.add(egui::Label::new(RichText::new(t("set.sample_heading")).heading().color(skin.text_main)).wrap());
        ui.add(egui::Label::new(RichText::new(t("set.sample_ja")).color(skin.text_main)).wrap());
        ui.add(egui::Label::new(RichText::new(t("set.sample_en")).color(skin.text_main)).wrap());
        ui.add(egui::Label::new(RichText::new(t("set.sample_small")).small().color(skin.text_muted)).wrap());
        // ボタンの字の見本（押せない見本のボタン）
        skin.btn(ui, false, t("set.sample_button"), BtnRole::Normal);
        skin.mono_wrap(ui, t("set.sample_code"), skin.text_main);
    });
}

fn keys(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    group(ui, skin, t("set.input"), |ui| {
        block(ui, skin, |ui| {
            label(ui, skin, t("set.send_key"));
            let names: Vec<&str> = SendKey::ALL.iter().map(|k| k.label()).collect();
            let cur = SendKey::ALL.iter().position(|k| *k == st.send_key).unwrap_or(0);
            if let Some(i) = segmented(ui, skin, &names, cur) {
                st.send_key = SendKey::ALL[i];
            }
            let note = match st.send_key {
                SendKey::CtrlEnter => t("set.send_note_ctrl"),
                SendKey::Enter => t("set.send_note_enter"),
            };
            ui.add_space(skin.sp(6.0));
            hint(ui, skin, note);
        });
    });
}

fn notifications(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    group(ui, skin, t("set.notifications"), |ui| {
        let desc = t("set.notify_desc");
        if switch_row(ui, skin, t("set.notify_title"), desc, st.notify) {
            st.notify = !st.notify;
        }
    });
}

fn startup(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    group(ui, skin, t("set.startup"), |ui| {
        let desc = t("set.startup_desc");
        if switch_row(ui, skin, t("set.startup_title"), desc, st.autostart) {
            st.set_autostart(!st.autostart);
        }
        // 自分で更新できる組み（自分用）だけ
        if st.can_update {
            skin.separator(ui, Some(0.0));
            if switch_row(ui, skin, t("set.update_title"), t("set.update_desc"), st.auto_update) {
                st.auto_update = !st.auto_update;
            }
        }
    });
    if let Some(err) = st.settings_error.clone() {
        ui.add_space(skin.sp(4.0));
        ui.label(RichText::new(err).small().color(skin.danger));
    }
}

fn pcs(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    // 3秒たったら削除の確認を戻す
    let now = ui.input(|i| i.time);
    if let Some((_, since)) = &st.pc_delete_armed {
        if now - *since > DELETE_CONFIRM_SECS {
            st.pc_delete_armed = None;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    group(ui, skin, t("set.pcs"), |ui| {
        if model.pcs.is_empty() {
            block(ui, skin, |ui| hint(ui, skin, t("set.no_pcs")));
        }
        // 手で並べた並び・手で付けた名前が先（サーバーの登録順・名乗りは、並べていない PC の分だけ）
        let ordered = st.ordered_pcs(model);
        let n = ordered.len();
        for (i, pc) in ordered.into_iter().enumerate() {
            if i > 0 {
                divider(ui, skin);
            }
            block(ui, skin, |ui| {
                ui.push_id(&pc.id, |ui| {
                    label(ui, skin, &st.pc_label(model, &pc.id));
                    if st.pc_has_own_name(&pc.id) {
                        hint(ui, skin, &tf("set.pc_own_name", &[("name", &(pc.name).to_string())]));
                    }
                    let (mark, col, note) = super::list::link_view(skin, &pc.link);
                    ui.label(RichText::new(format!("{mark} {note}")).small().strong().color(col));
                    let last = match st.pc_last_connected.get(&pc.id) {
                        Some(ms) => tf("set.last_connected", &[("at", &(jst_label(*ms)).to_string()), ("ago", &(elapsed_label(model.now_ms, *ms)).to_string())]),
                        None => t("set.never_connected").to_owned(),
                    };
                    hint(ui, skin, &last);
                    ui.add_space(skin.sp(6.0));
                    // 並びを替える（一覧・ステータスバー・新しい会話の PC の並びに効く）
                    skin.row(ui, |ui| {
                        if skin.btn(ui, i > 0, t("set.up"), BtnRole::Normal).clicked() {
                            st.move_pc(model, &pc.id, true);
                        }
                        if skin.btn(ui, i + 1 < n, t("set.down"), BtnRole::Normal).clicked() {
                            st.move_pc(model, &pc.id, false);
                        }
                    });
                    // 名前を付ける（空にして決めるとサーバーの名乗りに戻る）
                    let editing = st.pc_rename.as_ref().is_some_and(|(id, _, _)| *id == pc.id);
                    if editing {
                        let mut decided = false;
                        let mut cancelled = false;
                        skin.row(ui, |ui| {
                            if let Some((_, buf, fresh)) = st.pc_rename.as_mut() {
                                let r = skin.text_field(ui, true, TextEdit::singleline(buf).id_salt(("pc_rename", &pc.id)).hint_text(t("set.pc_name_hint")).char_limit(crate::settings_store::PC_NAME_MAX).desired_width(220.0));
                                // 書き換えを始めた最初の1コマだけ、字の欄にフォーカスを当てる
                                if std::mem::take(fresh) {
                                    r.request_focus();
                                }
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    decided = true;
                                }
                            }
                            let id = egui::Id::NULL.with(("pc_rename_row", &pc.id));
                            match order::confirm_row(ui, skin, Confirm { id, cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: t("set.ok"), run_role: BtnRole::Primary, can_run: true, danger: false, esc: true }) {
                                Some(Choice::Run) => decided = true,
                                Some(Choice::Cancel) => cancelled = true,
                                None => {}
                            }
                        });
                        if decided {
                            if let Some((id, buf, _)) = st.pc_rename.take() {
                                st.rename_pc(&id, &buf);
                            }
                        } else if cancelled {
                            st.pc_rename = None;
                        }
                    } else {
                        skin.row(ui, |ui| {
                            if skin.btn(ui, true, t("set.rename"), BtnRole::Normal).clicked() {
                                st.pc_rename = Some((pc.id.clone(), st.pc_label(model, &pc.id), true));
                            }
                            if st.pc_has_own_name(&pc.id) && skin.btn(ui, true, t("set.rename_reset"), BtnRole::Normal).clicked() {
                                st.rename_pc(&pc.id, "");
                            }
                        });
                    }
                    ui.add_space(skin.sp(6.0));
                    let armed_at = st.pc_delete_armed.as_ref().filter(|(id, _)| *id == pc.id).map(|(_, t)| *t);
                    let armed = armed_at.is_some();
                    // 1回目は小さく控えめな赤い字・押すと確認（もう一度押すと削除）の主張のあるボタンに変わる
                    let clicked = if armed { skin.btn(ui, true, t("set.delete_again"), BtnRole::Danger).clicked() } else { skin.quiet_danger_btn(ui, t("set.delete")).clicked() };
                    if clicked {
                        if let Some(since) = armed_at {
                            // 確認に変わって 0.4 秒たつまでの押しは受けない（1回目の連打）
                            if now - since >= DELETE_GUARD_SECS {
                                st.request_pc_removal(&pc.id, &pc.name);
                            }
                        } else {
                            st.pc_delete_armed = Some((pc.id.clone(), now));
                        }
                    }
                });
            });
        }
    });
}

/// 「PC の自動登録」: 起動した時に自分の PC を探して登録する入り切りと、「PC を探す」のボタン（今すぐ・消した PC も入れ直す）。結果の行（連携キーは含まない）を下に出す。
fn enroll(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    group(ui, skin, t("set.enroll"), |ui| {
        let desc = t("set.enroll_desc");
        if switch_row(ui, skin, t("set.enroll_title"), desc, st.auto_enroll) {
            st.auto_enroll = !st.auto_enroll;
        }
        divider(ui, skin);
        block(ui, skin, |ui| {
            let busy = st.enroll_busy;
            if skin.btn(ui, !busy, if busy { t("set.enroll_busy") } else { t("set.enroll_btn") }, BtnRole::Normal).clicked() {
                st.request_enroll();
            }
            ui.add_space(skin.sp(4.0));
            hint(ui, skin, t("set.enroll_note"));
            for l in st.enroll_lines.clone() {
                hint(ui, skin, &l);
            }
        });
    });
}

fn about(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    group(ui, skin, t("set.about"), |ui| {
        info_row(ui, skin, t("set.version"), &st.build_text());
        divider(ui, skin);
        info_row(ui, skin, t("set.license"), t("set.license_text"));
        divider(ui, skin);
        let path = st.settings_path_text();
        info_row(ui, skin, t("set.save_path"), &path);
        if !st.crash_text.is_empty() {
            divider(ui, skin);
            let text = st.crash_text.clone();
            block(ui, skin, |ui| {
                label(ui, skin, t("set.crash"));
                hint(ui, skin, t("set.crash_i"));
                hint(ui, skin, &text);
                super::copy::labeled(ui, skin, st, egui::Id::new("crash-copy"), t("set.crash_copy"), &text);
            });
        }
    });
}

// ---------------------------------------------------------------- 部品

/// カード外の太字の見出し（14・薄い色・上に余白）。
fn section(ui: &mut egui::Ui, skin: &Skin, title: &str) {
    ui.add_space(skin.sp(18.0));
    ui.label(RichText::new(title).small().strong().color(skin.text_muted));
    ui.add_space(skin.sp(4.0));
}

/// 見出しとカードのまとまり。98 は溝の枠（グループボックス）で、見出しは枠の上の線にかぶせる（枠の中の行は区切り線で分ける）。それ以外は「カード外の見出し＋カード」。
pub(super) fn group(ui: &mut egui::Ui, skin: &Skin, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    if !skin.double_edge() {
        section(ui, skin, title);
        card(ui, skin, add);
        return;
    }
    ui.add_space(skin.sp(14.0));
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(title.to_owned(), font, skin.text_main);
    let half = galley.size().y / 2.0;
    ui.add_space(half);
    let frame = skin.group_frame().inner_margin(skin.margin_lrtb(2.0, 2.0, (half + 4.0).floor(), 2.0));
    let out = skin.show_framed(ui, frame, Edge::Groove, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
    // 見出し: 枠の上の線を面の色で切って、その上に字（太字＝同じ字を 0.6 点ずらして重ねる）
    let pos = egui::pos2(out.response.rect.left() + 12.0, out.response.rect.top() - half);
    let cut = egui::Rect::from_min_size(pos - egui::vec2(4.0, 0.0), galley.size() + egui::vec2(8.6, 0.0));
    ui.painter().rect_filled(cut, CornerRadius::ZERO, skin.bg_base);
    ui.painter().galley(pos, galley.clone(), skin.text_main);
    ui.painter().galley(pos + egui::vec2(0.6, 0.0), galley, skin.text_main);
}

/// 角丸のカード（中の行は余白なしで並べ、区切り線で分ける）。
fn card(ui: &mut egui::Ui, skin: &Skin, add: impl FnOnce(&mut egui::Ui)) {
    skin.show_framed(ui, skin.group_frame(), Edge::Raised, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
}

/// カード内の1ブロック（左右 14・上下 10 の余白）。
pub(super) fn block(ui: &mut egui::Ui, skin: &Skin, add: impl FnOnce(&mut egui::Ui)) {
    Frame::NONE.inner_margin(skin.margin_xy(PAD, 10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = skin.sp(4.0);
        add(ui);
    });
}

/// カード内の行と行の間の区切り線（左 16 のインセット）。
pub(super) fn divider(ui: &mut egui::Ui, skin: &Skin) {
    if skin.double_edge() {
        // 98: 溝の2本線（灰＋白）
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        for (r, c) in skin.etched_line_pieces(rect.left() + 16.0, rect.right(), rect.top(), ppp) {
            ui.painter().rect_filled(r, CornerRadius::ZERO, c);
        }
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([rect.left_center() + Vec2::new(16.0, 0.0), rect.right_center()], Stroke::new(1.0, skin.border_sub));
}

/// 主ラベル（16）。
pub(super) fn label(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.text_main));
}

/// 補足（14・薄い色・折り返す・行間 1.45 倍）。
pub(super) fn hint(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small().line_height(Some(small_line(ui))).color(skin.text_muted)).wrap());
}

/// 「名前　値」の1行（値は薄い色で折り返す）。
fn info_row(ui: &mut egui::Ui, skin: &Skin, name: &str, value: &str) {
    block(ui, skin, |ui| {
        label(ui, skin, name);
        hint(ui, skin, value);
    });
}

/// ピル型スイッチの行。**行のどこを押しても**切り替わる。押されたら true（値は呼び出し側が反転する）。
fn switch_row(ui: &mut egui::Ui, skin: &Skin, title: &str, desc: &str, on: bool) -> bool {
    let width = ui.available_width();
    let pill = Vec2::new(48.0, 28.0);
    let text_w = (width - PAD * 2.0 - pill.x - 12.0).max(80.0);
    // 字の大きさは設定の「字の大きさ」に従う（スタイルの表から引く）
    let g_title = ui.painter().layout(title.to_owned(), egui::TextStyle::Body.resolve(ui.style()), skin.text_main, text_w);
    let g_desc = (!desc.is_empty()).then(|| ui.painter().layout(desc.to_owned(), egui::TextStyle::Small.resolve(ui.style()), skin.text_muted, text_w));
    let text_h = g_title.size().y + g_desc.as_ref().map_or(0.0, |g| g.size().y + 4.0);
    let height = (text_h + 20.0).max(skin.hit());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, title));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect.shrink(skin.sp(1.0)), CornerRadius::same(skin.rounding), skin.accent_soft);
    } else if resp.hovered() {
        p.rect_filled(rect.shrink(skin.sp(1.0)), CornerRadius::same(skin.rounding), skin.bg_elev);
    }
    let top = rect.center().y - text_h / 2.0;
    p.galley(egui::pos2(rect.left() + PAD, top), g_title.clone(), skin.text_main);
    if let Some(g) = g_desc {
        p.galley(egui::pos2(rect.left() + PAD, top + g_title.size().y + 4.0), g, skin.text_muted);
    }
    // スイッチ本体（ON=朱の塗り＋右に白丸・OFF=沈んだ地＋枠＋左に丸）。98 はチェックボックス（白地の凹みの四角・入っていればチェック）
    let sw = egui::Rect::from_center_size(egui::pos2(rect.right() - PAD - pill.x / 2.0, rect.center().y), pill);
    let r = CornerRadius::same((pill.y / 2.0) as u8);
    let knob_r = pill.y / 2.0 - 4.0;
    if skin.double_edge() {
        let box_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - PAD - 12.0, rect.center().y), Vec2::splat(24.0));
        p.rect_filled(box_rect, CornerRadius::ZERO, skin.bg_input);
        skin.paint_edge(p, box_rect, Edge::Sunken);
        if on {
            skin.paint_icon(p, super::skin::Icon::Check, box_rect.center(), 16.0, skin.text_main);
        }
    } else if skin.windowed() {
        let sr = CornerRadius::same(skin.rounding);
        let track_fill = if on { skin.accent } else { skin.bg_input };
        p.rect_filled(sw, sr, track_fill);
        p.rect_stroke(sw, sr, Stroke::new(1.5, skin.border_strong), egui::StrokeKind::Inside);
        let ins = sw.shrink(skin.sp(1.5));
        p.line_segment([ins.left_top(), ins.right_top()], Stroke::new(1.0, skin.bevel_lo));
        p.line_segment([ins.left_top(), ins.left_bottom()], Stroke::new(1.0, skin.bevel_lo));
        p.line_segment([ins.left_bottom(), ins.right_bottom()], Stroke::new(1.0, skin.bevel_hi));
        p.line_segment([ins.right_top(), ins.right_bottom()], Stroke::new(1.0, skin.bevel_hi));
        let ks = pill.y - 8.0;
        let kx = if on { sw.right() - 4.0 - ks } else { sw.left() + 4.0 };
        let knob = egui::Rect::from_min_size(egui::pos2(kx, sw.top() + 4.0), Vec2::splat(ks));
        let kfill = if on { skin.accent_fg } else { skin.bg_elev };
        p.rect_filled(knob, sr, kfill);
        p.rect_stroke(knob, sr, Stroke::new(1.5, skin.border_strong), egui::StrokeKind::Inside);
        let ki = knob.shrink(skin.sp(1.5));
        p.line_segment([ki.left_top(), ki.right_top()], Stroke::new(1.0, skin.bevel_hi));
        p.line_segment([ki.left_top(), ki.left_bottom()], Stroke::new(1.0, skin.bevel_hi));
        p.line_segment([ki.left_bottom(), ki.right_bottom()], Stroke::new(1.0, skin.bevel_lo));
        p.line_segment([ki.right_top(), ki.right_bottom()], Stroke::new(1.0, skin.bevel_lo));
    } else if on {
        p.rect_filled(sw, r, skin.accent);
        p.circle_filled(egui::pos2(sw.right() - pill.y / 2.0, sw.center().y), knob_r, skin.accent_fg);
    } else {
        p.rect_filled(sw, r, skin.bg_input);
        p.rect_stroke(sw, r, Stroke::new(1.5, skin.border_strong), egui::StrokeKind::Inside);
        let c = egui::pos2(sw.left() + pill.y / 2.0, sw.center().y);
        p.circle_filled(c, knob_r, skin.bg_card);
        p.circle_stroke(c, knob_r, Stroke::new(1.5, skin.border_strong));
    }
    if resp.has_focus() {
        p.rect_stroke(rect, CornerRadius::same(skin.rounding), Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
    }
    resp.clicked()
}

/// 窪み枠のセグメント選択（外枠を沈めた地・選んでいる1つだけが浮いて太字）。押した番を返す（今の物を押した時は None）。
fn segmented(ui: &mut egui::Ui, skin: &Skin, labels: &[&str], selected: usize) -> Option<usize> {
    let mut picked = None;
    if skin.double_edge() {
        // 98: ボタンを並べる（選んでいる1つが凹む）
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(skin.sp(6.0), skin.sp(6.0));
            for (i, l) in labels.iter().enumerate() {
                if skin.toggle_btn(ui, true, i == selected, *l).clicked() && i != selected {
                    picked = Some(i);
                }
            }
        });
        return picked;
    }
    if skin.windowed() {
        return skin.retro_segmented(ui, labels, selected);
    }
    let gap = 3.0;
    skin.segment_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // 選択肢の字は本文より1つ小さい（設定の「字の大きさ」に従う）
            let mut font = egui::TextStyle::Body.resolve(ui.style());
            font.size -= 1.0;
            // 字を大きくして 1 段に入らない（語の途中で折れる）時は、2 段に並べる（字は折り返さない）
            let total = labels.len().max(1);
            let widest = labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), Color32::PLACEHOLDER).size().x).fold(0.0, f32::max);
            let cols_for = |c: usize| (ui.available_width() - gap * (c as f32 - 1.0)) / c as f32;
            let cols = if widest + 12.0 <= cols_for(total) || total < 3 { total } else { total.div_ceil(2) };
            let seg_w = cols_for(cols);
            let galleys: Vec<_> = labels
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let color = if i == selected { skin.text_main } else { skin.text_muted };
                    ui.painter().layout((*l).to_owned(), font.clone(), color, seg_w - 4.0)
                })
                .collect();
            let h = galleys.iter().map(|g| g.size().y + 16.0).fold(skin.hit(), f32::max);
            ui.spacing_mut().item_spacing.y = gap;
            let rows: Vec<Vec<(usize, std::sync::Arc<egui::Galley>)>> = galleys.into_iter().enumerate().collect::<Vec<_>>().chunks(cols).map(<[_]>::to_vec).collect();
            for row in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (i, g) in row {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(seg_w, h), Sense::click());
                        let is_sel = i == selected;
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_sel, labels[i]));
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let p = ui.painter();
                        let rr = CornerRadius::same(skin.rounding.saturating_sub(1));
                        if is_sel {
                            p.rect_filled(rect, rr, skin.bg_card);
                            p.rect_stroke(rect, rr, Stroke::new(1.5, skin.border_strong), egui::StrokeKind::Inside);
                        } else if resp.is_pointer_button_down_on() {
                            p.rect_filled(rect, rr, skin.accent_soft);
                        } else if resp.hovered() {
                            p.rect_filled(rect, rr, skin.bg_elev);
                        }
                        if resp.has_focus() {
                            p.rect_stroke(rect, rr, Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
                        }
                        let pos = Align2::CENTER_CENTER.align_size_within_rect(g.size(), rect).min;
                        p.galley(pos, g.clone(), Color32::PLACEHOLDER);
                        if is_sel {
                            // 太字の代わりに、選んだ字を少し重ねて濃く見せる（egui に太字の字は無い）
                            p.galley(pos + Vec2::new(0.6, 0.0), g, Color32::PLACEHOLDER);
                        }
                        if resp.clicked() && !is_sel {
                            picked = Some(i);
                        }
                    }
                });
            }
        });
    picked
}

// ---------------------------------------------------------------- 時刻の字

/// Unix ミリ秒 → 日本時間の「1/10 11:58」。
pub(super) fn jst_label(ms: i64) -> String {
    super::when::month_day_time(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jst_label_is_japan_time() {
        assert_eq!(jst_label(1_796_871_600_000), "12/10 12:00");
        // UTC の 15:30 は日本の翌日 0:30（日付をまたぐ）
        assert_eq!(jst_label(1_796_916_600_000), "12/11 00:30");
        assert_eq!(jst_label(0), "1/1 09:00");
    }
}
