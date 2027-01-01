//! 偽のデータ（画面を作る・試すための見本）。本物のサーバーにはつながない。
//! 同じ `now_ms` なら毎回同じ中身になる（乱数は使わない＝画面写真の試験で動かない）。
//! PC 2台・会話 20 本（1本目だけ 300 塊・残りは数塊〜数十塊）・サイドバーの各タブの中身。

use crate::model::*;
use eframe::egui::{Color32, ColorImage};
use std::collections::HashMap;
use std::sync::Arc;

/// 1本目の会話（300 塊・サイドバーの中身が全部ある）の id。画面の初期表示・試験で使う。
pub const BIG_SESSION: &str = "local_fake-01";

const MIN: i64 = 60_000;

/// 答えを待つ許可の見本の道具（長い名前＝題で切れても動作の名前が残るかを見る）。
pub const PENDING_TOOL: &str = "mcp__build_server__run_remote_command";
/// 答えを待つ許可の見本の命令（複数行・大事な字は 2 行目より下＝低い枠でも見えない所があると分かるかを見る）。
pub const PENDING_COMMAND: &str = "git push origin main\n# 送った後、サーバーで入れ替える\nssh server 'cd /srv/app && git pull'\nssh server 'rm -rf /srv/app/data/old'   # 古いデータを消す\nssh server 'systemctl --user restart app.service'\ncurl -fsS https://example.invalid/health\n# 最後に古い控えを全部消してから作り直す。消した控えは元に戻せないので、残したい物があれば先に別の場所へ移してから実行すること\nssh server 'rm -rf /srv/app/backup'";

/// 偽のデータ一式。`now_ms` は「今」（経過時間の基準）。
pub fn model(now_ms: i64) -> Model {
    build(now_ms, &JA)
}

/// 同じ形で中身が英語の物（英語の画面の写し・紹介の写真）。
pub fn model_en(now_ms: i64) -> Model {
    build(now_ms, &EN)
}

fn build(now_ms: i64, w: &Words) -> Model {
    let pcs = vec![
        Pc { id: "charlie".into(), name: w.pcs[0].into(), link: PcLink::Connected },
        Pc { id: "bravo".into(), name: w.pcs[1].into(), link: PcLink::Connected },
    ];
    let mut sessions = Vec::new();
    let mut details = HashMap::new();
    for (i, (title, pc, ai, state, preview, mins, model, effort)) in (w.rows)().into_iter().enumerate() {
        let id = format!("local_fake-{:02}", i + 1);
        let last_ms = now_ms - mins * MIN;
        let n_blocks = if i == 0 { 300 } else { 6 + (i * 7) % 25 };
        details.insert(id.clone(), detail(w, i, title, n_blocks, last_ms, i == 0));
        sessions.push(Session {
            id,
            pc_id: pc.into(),
            title: title.into(),
            ai,
            state,
            preview: preview.into(),
            last_ms,
            model: (model != "-").then(|| model.to_owned()),
            effort: (effort != "-").then(|| effort.to_owned()),
            starred: false,
            online: true,
            presence: Default::default(),
            keepalive: Default::default(),
            alias: None,
            can_alias: false,
            meta: Some(meta_of(i, now_ms, mins)),
        });
    }

    let accounts = vec![
        AccountUsage {
            name: "Claude".into(),
            five_hour: Some(Quota { percent: 42.0, resets_ms: Some(now_ms + 95 * MIN) }),
            week: Some(Quota { percent: 71.0, resets_ms: Some(now_ms + 3 * 24 * 60 * MIN) }),
            others: vec![],
        },
        AccountUsage {
            name: "Codex".into(),
            five_hour: Some(Quota { percent: 8.0, resets_ms: Some(now_ms + 230 * MIN) }),
            week: Some(Quota { percent: 23.0, resets_ms: None }),
            others: vec![],
        },
    ];

    // PC ごとの使用量（ステータスバーに出す・PC によって値が違う）。枠の名前はサーバーの言葉のまま
    let usage = |name: &str, wins: &[(&str, f32, Option<i64>)]| PcUsage {
        name: name.into(),
        wins: wins.iter().map(|(l, p, back)| UsageWin { label: (*l).into(), percent: *p, resets_ms: back.map(|m| now_ms + m * MIN) }).collect(),
    };
    let pc_usage = HashMap::from([
        (
            "charlie".to_owned(),
            vec![usage("Claude", &[("5時間", 42.0, Some(95)), ("週", 71.0, Some(3 * 24 * 60))]), usage("Codex", &[("5時間", 8.0, Some(230)), ("週", 23.0, None)])],
        ),
        ("bravo".to_owned(), vec![usage("Claude", &[("5時間", 15.0, Some(40)), ("週", 38.0, Some(2 * 24 * 60))])]),
    ]);

    // 全部の力＝ボタンは全部押せる（Caps の既定）。サーバーが素性（作業フォルダ・作った時刻）も教える形
    let listed_pcs = pcs.iter().map(|p| p.id.clone()).collect();
    Model { now_ms, pcs, sessions, details, accounts, pc_usage, ai_caps: Default::default(), app_ids: Default::default(), fwd_targets: Default::default(), caps: Caps { can_meta: true, ..Caps::default() }, pane_caps: Default::default(), new_session: new_session_options(), one_watch_pcs: Default::default(), no_ctx_pcs: Default::default(), term_pcs: vec![], term_conv_pcs: vec![], term: None, projects: Default::default(), archive: Default::default(), listed_pcs, screens: screens() }
}

/// 画面共有の見本: 2 台とも映せて、作った模様の画像が 1 枚ある（実際の画面は撮らない）。
fn screens() -> HashMap<String, ScreenShare> {
    ["charlie", "bravo"].into_iter().map(|id| (id.to_owned(), screen_share(screen_picture(640, 360)))).collect()
}

/// 映せる PC の形（画像 1 枚を置いた物・試験も使う）。
pub fn screen_share(image: ColorImage) -> ScreenShare {
    let picture = Arc::new(PictureSlot::default());
    picture.put(picture.generation(), 1, image);
    ScreenShare { state: ScreenState::Ready, monitors: Vec::new(), late: false, picture, roi: false, keys: true, blocked: false, cursor: None, note: None, raw: false, ime: None, video: None, tailscale: false, outdated: false }
}

/// 作った模様の画像（外の枠・斜めの地・ウィンドウの形の四角）。縦横の比と端が欠けていないかを見た目で確かめられる。
pub fn screen_picture(w: usize, h: usize) -> ColorImage {
    let mut img = ColorImage::filled([w, h], Color32::BLACK);
    let boxes: [(f32, f32, f32, f32, Color32); 4] = [
        (0.04, 0.08, 0.52, 0.78, Color32::from_rgb(244, 241, 234)),
        (0.56, 0.12, 0.95, 0.52, Color32::from_rgb(32, 36, 48)),
        (0.40, 0.58, 0.90, 0.90, Color32::from_rgb(226, 170, 90)),
        (0.00, 0.94, 1.00, 1.00, Color32::from_rgb(20, 24, 34)),
    ];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = Color32::from_rgb((40.0 + 60.0 * fy) as u8, (80.0 + 70.0 * fx) as u8, (120.0 + 80.0 * fy) as u8);
            if let Some(b) = boxes.iter().rev().find(|b| fx >= b.0 && fx < b.2 && fy >= b.1 && fy < b.3) {
                // ウィンドウの上のバーと、字の行らしい縞
                let inner = (fy - b.1) * h as f32;
                c = if inner < h as f32 * 0.05 { Color32::from_rgb(90, 100, 130) } else if (inner as usize / (h / 36).max(1)) % 3 == 2 && fx < b.2 - 0.08 && fx > b.0 + 0.02 { Color32::from_rgb(120, 125, 135) } else { b.4 };
            }
            if x < 4 || y < 4 || x + 4 >= w || y + 4 >= h {
                c = Color32::from_rgb(230, 60, 60); // 端の赤い枠（欠けたら分かる）
            }
            img[(x, y)] = c;
        }
    }
    img
}

/// 会話の素性の見本（作業フォルダ・作った時刻・枝）。`i` は何本目か・`mins` は最後に動いたのが何分前か。
fn meta_of(i: usize, now_ms: i64, mins: i64) -> SessionMeta {
    // 会話の並びと同じ順（PC に合わせた作業フォルダ・`~` はホーム）
    const CWDS: [&str; 20] = [
        "C:/Users/user/my-tools",
        "C:/Users/user/my-tools",
        "D:/work/documents",
        "C:/Users/user/.claude",
        "D:/work/schedules",
        "C:/Users/user/my-sheets",
        "C:/Users/user/my-site",
        "C:/Users/user2/my-tools",
        "C:/Users/user/my-tools",
        "~",
        "C:/Users/user/.claude",
        "~",
        "C:/Users/user/my-tools",
        "D:/work/documents",
        "C:/Users/user/claude-memory",
        "C:/Users/user/my-tools",
        "C:/Users/user2/my-tools",
        "~",
        "~",
        "D:/work/schedules",
    ];
    // 作った時刻は、最後に動いた時刻より前（会話ごとに違う間隔）
    let created = now_ms - (mins + 40 + (i as i64 * 53) % 400) * MIN;
    SessionMeta { cwd: Some(CWDS[i].to_owned()), created_ms: Some(created), branch: (i % 3 == 0).then(|| "main".to_owned()) }
}

/// 「新しい会話」の候補の見本（フォルダ・モデルとエフォートの表・権限）。
fn new_session_options() -> NewSessionOptions {
    let folder = |pc: &str, path: &str| FolderChoice { pc_id: pc.into(), path: path.into() };
    let model = |ai: AiKind, name: &str, efforts: &[&str]| ModelChoice { ai, name: name.into(), efforts: efforts.iter().map(|e| (*e).to_owned()).collect() };
    NewSessionOptions {
        folders: vec![
            folder("charlie", "C:/Users/user/my-tools"),
            folder("charlie", "C:/Users/user/.claude"),
            folder("charlie", "C:/Users/user/claude-memory"),
            folder("charlie", "C:/Users/user/my-site"),
            folder("charlie", "C:/Users/user/my-sheets"),
            folder("bravo", "C:/Users/user2/my-tools"),
            folder("bravo", "D:/work/schedules"),
            folder("bravo", "D:/work/documents"),
        ],
        models: vec![
            model(AiKind::Claude, "opus", &["low", "medium", "high", "xhigh", "max"]),
            model(AiKind::Claude, "sonnet", &["low", "medium", "high"]),
            model(AiKind::Claude, "haiku", &[]),
            model(AiKind::Codex, "gpt-5", &["low", "medium", "high"]),
            model(AiKind::Antigravity, "gemini", &[]),
            model(AiKind::Local, "qwen", &[]),
        ],
        permissions: vec![PermissionMode::AskEach, PermissionMode::Plan],
        ..Default::default()
    }
}

// ---------------------------------------------------------------- 画面の頼みを偽のデータへ反映する

/// 画面が積んだ頼みを全部、偽のデータへ反映する（本物では core がサーバーへ送る所）。
/// 新しい会話が出来たらそれを選ぶ。戻り値は「何か反映したか」（true なら描き直しを頼む）。
pub fn apply_all(model: &mut Model, st: &mut crate::ui::UiState) -> bool {
    let actions = st.take_actions();
    let any = !actions.is_empty();
    for a in &actions {
        if let Some(id) = apply(model, a) {
            st.select(id);
        }
        if let Action::SendFiles { session, .. } = a {
            st.attach_finished(session, true); // 偽のサーバーは置いた事にする（カードを消す）
        }
        if matches!(a, Action::NewSession { files, .. } if !files.is_empty()) {
            st.attach_finished(crate::model::NEW_ATTACH_KEY, true); // 新しい会話に付けたカードも
        }
        if let Action::MakeFolder { pc, parent, name } = a {
            st.mkdir_done(pc, true, Some(fake_folder_path(parent.as_deref(), name)), "フォルダを作りました".to_owned());
        }
    }
    any
}

/// 偽のサーバーが作るフォルダの道（親が無ければホーム）。
fn fake_folder_path(parent: Option<&str>, name: &str) -> String {
    format!("{}/{name}", parent.unwrap_or("C:/Users/user").trim_end_matches('/'))
}

/// 頼み1つを偽のデータへ反映する。新しい会話が出来たらその id を返す。
pub fn apply(model: &mut Model, action: &Action) -> Option<String> {
    match action {
        Action::Send { session, text } => push_user(model, session, text),
        Action::Reply { session, card_id, text, .. } => {
            for_card(model, session, card_id, |k| {
                if let BlockKind::Reply(r) = k {
                    r.sent = Some(text.clone());
                }
            });
            push_user(model, session, text);
        }
        Action::SendLater { session, text } => {
            if let Some(d) = model.details.get_mut(session) {
                d.queued.push(text.clone());
            }
        }
        Action::QueueRemove { session, index, text } => {
            if let Some(d) = model.details.get_mut(session) {
                if let Some(i) = d.queued.get(*index).filter(|t| *t == text).map(|_| *index).or_else(|| d.queued.iter().position(|t| t == text)) {
                    d.queued.remove(i);
                    if i < d.queued_paused.len() {
                        d.queued_paused.remove(i);
                    }
                }
            }
        }
        Action::QueueMove { session, from, to, text } => {
            if let Some(d) = model.details.get_mut(session) {
                if let Some(i) = d.queued.get(*from).filter(|t| *t == text).map(|_| *from).or_else(|| d.queued.iter().position(|t| t == text)) {
                    d.queued_paused.resize(d.queued.len(), false);
                    let (t, paused) = (d.queued.remove(i), d.queued_paused.remove(i));
                    let to = (*to).min(d.queued.len());
                    d.queued.insert(to, t);
                    d.queued_paused.insert(to, paused);
                }
            }
        }
        // 偽のデータの「今すぐ送る」: 作業中の会話はサーバーと同じに断る（並びのまま）・止まっている会話には送る
        Action::QueueNow { session, index, text } => {
            let working = model.session(session).is_some_and(|s| s.state == SessionState::Working);
            let listed = model.details.get(session).is_some_and(|d| d.queued.get(*index) == Some(text));
            if listed && !working {
                if let Some(d) = model.details.get_mut(session) {
                    d.queued.remove(*index);
                    if *index < d.queued_paused.len() {
                        d.queued_paused.remove(*index);
                    }
                }
                push_user(model, session, text);
            }
        }
        // 偽のデータのサーバーの預かり: 取り消す（編集は入力欄へ戻すのを画面がする）・今すぐ送信＝送る
        Action::SrvQueueCancel { session, id, .. } => {
            if let Some(d) = model.details.get_mut(session) {
                d.srv_queued.retain(|q| q.id != *id || q.sending);
            }
        }
        Action::SrvQueueGo { session, id } => {
            if let Some(d) = model.details.get_mut(session) {
                for q in d.srv_queued.iter_mut().filter(|q| q.id == *id || q.held) {
                    q.held = false;
                    q.note = "後で送ります（作業の区切りで PC が送信）".into();
                }
            }
        }
        // 偽のデータの「閉じて送る」: 画面（ダイアログ）を閉じて、預かりの文を流れへ送る
        Action::SrvQueueClose { session } => {
            let texts: Vec<String> = model.details.get(session).map(|d| d.srv_queued.iter().filter(|q| q.can_close).map(|q| q.text.clone()).collect()).unwrap_or_default();
            if let Some(d) = model.details.get_mut(session) {
                d.srv_queued.retain(|q| !q.can_close);
            }
            for t in texts {
                push_user(model, session, &t);
            }
        }
        Action::SrvQueueNow { session, id } => {
            let text = model.details.get(session).and_then(|d| d.srv_queued.iter().find(|q| q.id == *id && q.can_now)).map(|q| q.text.clone());
            if let Some(t) = text {
                if let Some(d) = model.details.get_mut(session) {
                    d.srv_queued.retain(|q| q.id != *id);
                }
                push_user(model, session, &t);
            }
        }
        // 偽のデータの確かめた後の「作業を止めて送信」: 預かりの文を外して流れへ送る
        Action::SrvQueueStop { session, id } => {
            let text = model.details.get(session).and_then(|d| d.srv_queued.iter().find(|q| q.id == *id && !q.sending)).map(|q| q.text.clone());
            if let Some(t) = text {
                if let Some(d) = model.details.get_mut(session) {
                    d.srv_queued.retain(|q| q.id != *id);
                }
                push_user(model, session, &t);
            }
        }
        Action::Stop { session } => set_state(model, session, SessionState::Stopped, "止めました"),
        Action::More { .. } => {} // 偽のデータは前の方を持たない
        Action::Perm { session, card_id, answer, .. } => {
            for_card(model, session, card_id, |k| {
                if let BlockKind::Permission(c) = k {
                    c.answer = Some(answer.clone());
                }
            });
            set_state(model, session, SessionState::Working, "続きを進めています");
        }
        Action::Ask { session, card_id, answers, .. } => {
            for_card(model, session, card_id, |k| {
                if let BlockKind::Ask(c) = k {
                    c.answers = Some(answers.clone());
                }
            });
            set_state(model, session, SessionState::Working, "答えを読んでいます");
        }
        Action::Plan { session, card_id, answer, .. } => {
            for_card(model, session, card_id, |k| {
                if let BlockKind::Plan(c) = k {
                    c.answer = Some(answer.clone());
                }
            });
            set_state(model, session, SessionState::Working, "計画を進めています");
        }
        Action::NewSession { pc, ai, model: m, effort, text, .. } => {
            return Some(new_session(model, pc, ai.clone(), m.clone(), effort.clone(), text.clone(), text));
        }
        Action::Handoff { from_session, draft, text } => {
            let from = model.session(from_session).map(|s| s.title.clone()).unwrap_or_default();
            let first = if text.is_empty() { format!("（「{from}」から引き継ぎ）") } else { format!("（「{from}」から引き継ぎ）{text}") };
            let title = format!("{from}（引き継ぎ）");
            return Some(new_session(model, &draft.pc_id, draft.ai.clone(), draft.model.clone(), draft.effort.clone(), title, &first));
        }
        Action::OpenOnPc { .. } | Action::OpenTerminal { .. } => {}
        // 偽のデータには転送を受けられる会話が無い（`fwd_targets` が空＝右クリックにも出ない）
        Action::Forward { .. } => {}
        // 偽のサーバーは作った事にして、候補へ足す（`apply_all` が画面へ「作れた」を返す）
        Action::MakeFolder { pc, parent, name } => {
            let path = fake_folder_path(parent.as_deref(), name);
            if !model.new_session.folders.iter().any(|f| f.pc_id == *pc && f.path == path) {
                model.new_session.folders.push(FolderChoice { pc_id: pc.clone(), path });
            }
        }
        // 物の塊の中身は偽のデータでは取らない（見本の物は最初から取れた形で入れる）
        Action::ObjFetch { .. } | Action::ObjOpen { .. } | Action::ObjSave { .. } | Action::ObjReveal { .. } => {}
        // 偽のデータには PC のターミナルが無い（`term_pcs` が空＝ボタンも出ない）
        Action::TermOpen { .. } | Action::TermInput { .. } | Action::TermKeys { .. } | Action::TermCtrlC { .. } | Action::TermClose { .. } | Action::TermResize { .. } => {}
        // 偽のデータにはプロジェクトが無い（`projects` が空＝「プロジェクト別」も灰色）
        Action::ProjNew { .. } | Action::ProjRename { .. } | Action::SetModel { .. } | Action::SetPerm { .. } | Action::SetKeepalive { .. } | Action::SetAlias { .. } | Action::ProjShift { .. } | Action::ProjOrder { .. } | Action::ProjDelete { .. } | Action::ProjMove { .. } | Action::ProjPin { .. } | Action::ProjMoveTo { .. } | Action::ArchSet { .. } | Action::ArchRestoreProj { .. } | Action::ProjDeleteAll { .. } => {}
        Action::SendFiles { session, text, files, .. } => {
            let names: Vec<String> = files.iter().map(|f| format!("添付: {}", f.name)).collect();
            let all = if text.is_empty() { names.join("
") } else { format!("{text}
{}", names.join("
")) };
            push_user(model, session, &all);
        }
    }
    None
}

fn for_card(model: &mut Model, sid: &str, card_id: &str, f: impl FnOnce(&mut BlockKind)) {
    let Some(d) = model.details.get_mut(sid) else { return };
    let hit = d.blocks.iter_mut().find(|b| match &b.kind {
        BlockKind::Permission(c) => c.id == card_id,
        BlockKind::Ask(c) => c.id == card_id,
        BlockKind::Plan(c) => c.id == card_id,
        BlockKind::Reply(c) => c.id == card_id,
        _ => false,
    });
    if let Some(b) = hit {
        f(&mut b.kind);
    }
}

fn push_user(model: &mut Model, sid: &str, text: &str) {
    let now = model.now_ms;
    if let Some(d) = model.details.get_mut(sid) {
        let seq = d.blocks.last().map_or(0, |b| b.seq + 1);
        d.blocks.push(Block { seq, ms: now, kind: BlockKind::User(text.to_owned()) });
    }
    set_state(model, sid, SessionState::Working, "送られた字を読んでいます");
}

fn set_state(model: &mut Model, sid: &str, state: SessionState, preview: &str) {
    let now = model.now_ms;
    if let Some(s) = model.sessions.iter_mut().find(|s| s.id == sid) {
        s.state = state;
        s.preview = preview.to_owned();
        s.last_ms = now;
    }
}

/// 新しい会話を一覧の先頭に足す（題は最初の字の頭）。
fn new_session(model: &mut Model, pc: &str, ai: AiKind, m: Option<String>, effort: Option<String>, title_from: String, first_text: &str) -> String {
    let id = format!("local_new-{:02}", model.sessions.len() + 1);
    let one_line = title_from.lines().next().unwrap_or("").trim().to_owned();
    let mut title: String = one_line.chars().take(24).collect();
    if title.is_empty() {
        title = "新しい会話".to_owned();
    }
    model.sessions.insert(
        0,
        Session {
            id: id.clone(),
            pc_id: pc.to_owned(),
            title,
            ai,
            state: SessionState::Working,
            preview: "始めています".to_owned(),
            last_ms: model.now_ms,
            model: m,
            effort,
            starred: false,
            online: true,
            presence: Default::default(),
            keepalive: Default::default(),
            alias: None,
            can_alias: false,
            meta: None,
        },
    );
    model.details.insert(id.clone(), SessionDetail { blocks: vec![Block { seq: 0, ms: model.now_ms, kind: BlockKind::User(first_text.to_owned()) }], ..Default::default() });
    id
}

// ---------------------------------------------------------------- 見本の言葉（日本語・英語）

/// 一覧の 1 本: (題, PC, AI, 状態, 様子・問いの頭, 何分前, モデル, エフォート)。
type Row = (&'static str, &'static str, AiKind, SessionState, &'static str, i64, &'static str, &'static str);

/// 見本の字の 1 組（言葉ごと）。並びと数は日本語・英語で同じ。
struct Words {
    /// PC の名前（短くしても読める長さ）: charlie, bravo。
    pcs: [&'static str; 2],
    rows: fn() -> [Row; 20],
    /// 会話の最初の発言（`{title}` に題）。
    first: &'static str,
    users: [&'static str; 6],
    assistants: [&'static str; 6],
    tools: [(&'static str, &'static str, &'static str); 5],
    thinking: &'static str,
    deny: &'static str,
    reply_question: &'static str,
    reply_options: [&'static str; 3],
    pending_command: &'static str,
    plan: &'static str,
    /// 見本の 3 本（Claude の許可待ち・Codex の作業中・Antigravity の終わった）の終わりの方の流れ。
    endings: [[Line; 4]; 3],
    /// 右のパネル: 変わったファイル 3 つ分の行・文書 2 つ・ターミナル 3 つの出力・タスク 4 つ。
    diffs: [&'static [(DiffKind, &'static str)]; 3],
    docs: [(&'static str, &'static str); 2],
    status: &'static str,
    tasks: [&'static str; 4],
    ask: AskWords,
}

struct AskWords {
    header: [&'static str; 2],
    question: [&'static str; 2],
    first: [(&'static str, &'static str); 2],
    second: [(&'static str, &'static str); 3],
}

/// 終わりの方の流れの 1 塊。
#[derive(Clone, Copy)]
enum Line {
    User(&'static str),
    Ai(&'static str),
    Tool(&'static str, &'static str, &'static str),
    Thinking(&'static str),
}

/// 見本の 3 本が一覧の何本目か（0 始まり）。
const ENDING_ROWS: [usize; 3] = [1, 7, 12];

fn rows_ja() -> [Row; 20] {
    use AiKind::{Antigravity, Claude, Codex, Local};
    use SessionState::{Attention, Done, Failed, Stopped, Waiting, Working};
    #[rustfmt::skip]
    let rows: [Row; 20] = [
        ("タスク管理アプリの画面を作る", "charlie", Claude, Working, "src/app.py を編集中", 0, "opus", "high"),
        ("サーバーの通知の監視を直す", "charlie", Claude, Waiting, "git push origin main を走らせてよいですか？", 3, "sonnet", "medium"),
        ("書類の様式を揃える", "bravo", Claude, Waiting, "どちらの様式に合わせますか？（A: 旧様式 / B: 新様式）", 12, "sonnet", "medium"),
        ("防犯カメラの録画の容量", "charlie", Codex, Attention, "録画が 85% まで溜まっています", 25, "gpt-5", "high"),
        ("作業の予定表を作る", "bravo", Claude, Attention, "予定表の下書きができました", 41, "opus", "high"),
        ("表の数字の突き合わせ", "charlie", Claude, Working, "11月分の表を読んでいます", 1, "sonnet", "high"),
        ("ホームページの文言の確認", "charlie", Antigravity, Working, "トップページの文を読み直し中", 2, "gemini", "-"),
        ("README を英語にする", "bravo", Codex, Working, "README.md を英語にしています", 6, "gpt-5", "medium"),
        ("スマホアプリの版を上げる", "charlie", Claude, Failed, "ビルドが止まりました（署名鍵が見つかりません）", 55, "sonnet", "medium"),
        ("ログインの切れた CLI を調べる", "bravo", Codex, Failed, "ログインが切れています", 90, "gpt-5", "low"),
        ("配信サーバーのダッシュボードの色", "charlie", Claude, Done, "色を暗い画面に合わせました", 130, "sonnet", "low"),
        ("ネットワーク図の更新", "bravo", Claude, Done, "図を更新しました", 200, "sonnet", "medium"),
        ("締め切り順に並べ替える", "charlie", Antigravity, Done, "テストが通りました", 320, "gemini", "-"),
        ("料金の計算式", "bravo", Claude, Done, "式をテストで確かめました", 480, "opus", "high"),
        ("バックアップの確認", "charlie", Claude, Done, "昨夜の分は全部通っていました", 700, "haiku", "low"),
        ("スマホの通知の試験", "charlie", Codex, Stopped, "止めました", 900, "gpt-5", "medium"),
        ("古いスクリプトの片付け", "bravo", Claude, Stopped, "止めました（途中）", 1500, "sonnet", "low"),
        ("ローカル LLM の速さ比べ", "charlie", Local, Done, "3 モデルを比べました", 2200, "qwen", "-"),
        ("議事録のまとめ", "bravo", Claude, Done, "まとめを書きました", 3000, "sonnet", "medium"),
        ("設計図の寸法の読み取り", "bravo", AiKind::Other("Gemini CLI".into()), Done, "寸法表を作りました", 4300, "gemini", "-"),
    ];
    rows
}

fn rows_en() -> [Row; 20] {
    use AiKind::{Antigravity, Claude, Codex, Local};
    use SessionState::{Attention, Done, Failed, Stopped, Waiting, Working};
    #[rustfmt::skip]
    let rows: [Row; 20] = [
        ("Build the to-do app screen", "charlie", Claude, Working, "Editing src/app.py", 0, "opus", "high"),
        ("Fix the server alert monitor", "charlie", Claude, Waiting, "Can I run git push origin main?", 3, "sonnet", "medium"),
        ("Unify the document layout", "bravo", Claude, Waiting, "Which layout should I use? (A: old / B: new)", 12, "sonnet", "medium"),
        ("Camera recording storage", "charlie", Codex, Attention, "Storage is 85% full", 25, "gpt-5", "high"),
        ("Make a work schedule", "bravo", Claude, Attention, "The draft schedule is ready", 41, "opus", "high"),
        ("Check the spreadsheet totals", "charlie", Claude, Working, "Reading November's sheet", 1, "sonnet", "high"),
        ("Review the website copy", "charlie", Antigravity, Working, "Rereading the home page", 2, "gemini", "-"),
        ("Translate README to English", "bravo", Codex, Working, "Translating README.md", 6, "gpt-5", "medium"),
        ("Release the phone app", "charlie", Claude, Failed, "Build stopped: signing key not found", 55, "sonnet", "medium"),
        ("Check the signed-out CLI", "bravo", Codex, Failed, "You're signed out", 90, "gpt-5", "low"),
        ("Dashboard colors", "charlie", Claude, Done, "Matched the dark theme", 130, "sonnet", "low"),
        ("Update the network diagram", "bravo", Claude, Done, "Diagram updated", 200, "sonnet", "medium"),
        ("Sort tasks by due date", "charlie", Antigravity, Done, "All tests passed", 320, "gemini", "-"),
        ("Pricing formula", "bravo", Claude, Done, "Checked with tests", 480, "opus", "high"),
        ("Check the backups", "charlie", Claude, Done, "Last night's run succeeded", 700, "haiku", "low"),
        ("Test phone notifications", "charlie", Codex, Stopped, "Stopped", 900, "gpt-5", "medium"),
        ("Clean up old scripts", "bravo", Claude, Stopped, "Stopped partway", 1500, "sonnet", "low"),
        ("Compare local LLM speed", "charlie", Local, Done, "Compared 3 models", 2200, "qwen", "-"),
        ("Summarize meeting notes", "bravo", Claude, Done, "Summary written", 3000, "sonnet", "medium"),
        ("Read drawing dimensions", "bravo", AiKind::Other("Gemini CLI".into()), Done, "Made a dimension table", 4300, "gemini", "-"),
    ];
    rows
}

const JA: Words = Words {
    pcs: ["自宅", "会社"],
    rows: rows_ja,
    first: "{title}をお願いします。",
    users: [
        "締め切り順に並べてください。",
        "この前の続きをお願いします。",
        "README を英語にしてください。",
        "それで大丈夫です。進めてください。",
        "エラーが出ました。見てもらえますか？",
        "終わったら、結果を短く教えてください。",
    ],
    assistants: [
        "わかりました。まず一覧の並べ方を確認してから、直します。",
        "3 件のファイルを読みました。並び順は tasks.py で決まっています。",
        "テストを 30 件実行して、すべて通りました。変えた所は次のとおりです。",
        "原因は、日付の書き方が 2 通り混ざっていたことでした。読み込むときにそろえます。",
        "この一覧は、締め切りの早い順に並びます。締め切りのないタスクは一番下にまとめ、同じ日のものは作った順に並べます。並び順はいつでも画面の上のメニューから変えられます。",
        "次の 2 つのどちらかで進められます。A は小さな直し、B は作り直しです。どちらにしますか？",
    ],
    tools: [
        ("Read", "tasks.py", "1  #!/usr/bin/env python3\n2  \"\"\"タスクの一覧\"\"\"\n3  import datetime\n..."),
        ("Bash", "python -m pytest -q", "..............................\n30 passed in 1.42s"),
        ("Grep", "並べ替えの呼び出しを探す", "tasks.py:42: def sort_tasks(items):\napp.py:17: sort_tasks(items)"),
        ("Edit", "README.md の表を直す", "old: | 並び順 | 作った順 |\nnew: | 並び順 | 締め切り順 |"),
        ("Glob", "**/*.py", "src/app.py\nsrc/tasks.py\ntests/test_tasks.py"),
    ],
    thinking: "どの順で直すと戻しやすいかを考えています。まず読むだけの所から入り、書き換えは最後にまとめます。",
    deny: "先にテストを書いてから直してください",
    reply_question: "このまま進めてよいですか？",
    reply_options: ["はい", "いいえ", "あとで見る"],
    pending_command: PENDING_COMMAND,
    plan: "# 計画\n\n1. `tasks.py` の並び順を読む\n2. 締め切り順の並べ替えを **別の関数** にする\n3. テストを足して通す\n\n- 直すのは `tasks.py` だけ\n- 戻し方: `git revert`",
    endings: [
        [
            Line::User("通知が届かないことがあります。直してもらえますか？"),
            Line::Ai("原因は、通知の確認が 1 回だけだったことでした。届くまで 3 回確かめるように直しました。"),
            Line::Tool("Bash", "python -m pytest -q", "30 passed in 1.42s"),
            Line::Ai("テストは通りました。変更を GitHub に送ってよければ、許可してください。"),
        ],
        [
            Line::User("README を英語にしてください。"),
            Line::Ai("わかりました。見出しから順に英語にしていきます。"),
            Line::Tool("Read", "README.md", "# タスク管理\n締め切り順にタスクを並べます。"),
            Line::Thinking("「使い方」の章を英語にしています。"),
        ],
        [
            Line::User("タスクを締め切り順に並べてください。"),
            Line::Tool("Edit", "src/tasks.py", "-    return items\n+    return sorted(items, key=lambda t: t.due)"),
            Line::Tool("Bash", "python -m pytest -q", "30 passed in 1.42s"),
            Line::Ai("締め切りの早い順に並ぶようにしました。テストは 30 件すべて通りました。"),
        ],
    ],
    diffs: [
        &[(DiffKind::Context, "# タスクの一覧"), (DiffKind::Add, "def sort_tasks(items):"), (DiffKind::Add, "    return sorted(items, key=due_date)"), (DiffKind::Skip, "⋯ 大きい直し（0 行 → 210 行）")],
        &[(DiffKind::Context, "def show_list(items):"), (DiffKind::Remove, "    print(items)"), (DiffKind::Add, "    for item in sort_tasks(items):"), (DiffKind::Context, "        print(item)")],
        &[(DiffKind::Remove, "（準備中）"), (DiffKind::Add, "締め切りの早い順に並びます。")],
    ],
    docs: [
        ("計画.md", "# タスク管理アプリ\n\n## 3つの画面\n- 左: タスクの一覧\n- 真ん中: 詳しい内容\n- 右: 予定表\n\n**まずは**追加・完了・締め切り順の並べ替えから始める。"),
        ("メモ.md", "# メモ\n\n1. 日付は年-月-日でそろえる\n2. 画面は入力があった時だけ描き直す"),
    ],
    status: " M src/app.py\n?? README.md",
    tasks: ["データの形を決める", "見本のデータを作る", "一覧の画面を作る", "テストと画面の確認"],
    ask: AskWords {
        header: ["様式", "出す物"],
        question: ["どちらの様式に合わせますか？", "一緒に作る物を選んでください。"],
        first: [("A: 旧様式", "今まで使っていた書類の形"), ("B: 新様式", "取引先に頼まれた新しい形")],
        second: [("PDF", ""), ("Excel", "計算式つき"), ("送り状", "")],
    },
};

const EN: Words = Words {
    pcs: ["Home", "Work"],
    rows: rows_en,
    first: "Please help me with this: {title}.",
    users: [
        "Sort them by due date.",
        "Please continue from last time.",
        "Translate the README into English.",
        "Looks good. Go ahead.",
        "I got an error. Can you take a look?",
        "When you're done, tell me the result briefly.",
    ],
    assistants: [
        "Sure. I'll check how the list is sorted first, then fix it.",
        "I read 3 files. The order is decided in tasks.py.",
        "I ran 30 tests and all of them passed. Here is what changed.",
        "The cause was two different date formats. I'll normalize them when loading.",
        "This list is sorted by the nearest due date. Tasks without a due date go to the bottom, and tasks due on the same day keep the order you created them. You can change the order from the menu at the top.",
        "We can go one of two ways: A is a small fix, B is a rewrite. Which do you prefer?",
    ],
    tools: [
        ("Read", "tasks.py", "1  #!/usr/bin/env python3\n2  \"\"\"To-do list\"\"\"\n3  import datetime\n..."),
        ("Bash", "python -m pytest -q", "..............................\n30 passed in 1.42s"),
        ("Grep", "Find where the list is sorted", "tasks.py:42: def sort_tasks(items):\napp.py:17: sort_tasks(items)"),
        ("Edit", "Fix the table in README.md", "old: | Order | Created |\nnew: | Order | Due date |"),
        ("Glob", "**/*.py", "src/app.py\nsrc/tasks.py\ntests/test_tasks.py"),
    ],
    thinking: "Working out an order that is easy to undo: read first, then make all the edits at the end.",
    deny: "Write the test first, then fix it",
    reply_question: "Can I go ahead?",
    reply_options: ["Yes", "No", "Later"],
    pending_command: "git push origin main\n# Then update the server\nssh server 'cd /srv/app && git pull'\nssh server 'systemctl --user restart app.service'\ncurl -fsS https://example.invalid/health",
    plan: "# Plan\n\n1. Read how `tasks.py` sorts the list\n2. Move sorting by due date into **its own function**\n3. Add tests and run them\n\n- Only `tasks.py` changes\n- To undo: `git revert`",
    endings: [
        [
            Line::User("Alerts sometimes don't arrive. Can you fix it?"),
            Line::Ai("The alert was only checked once. It now retries up to 3 times until it arrives."),
            Line::Tool("Bash", "python -m pytest -q", "30 passed in 1.42s"),
            Line::Ai("The tests pass. Please allow me to push the change to GitHub."),
        ],
        [
            Line::User("Translate the README into English."),
            Line::Ai("Sure. I'll translate it section by section, starting with the headings."),
            Line::Tool("Read", "README.md", "# To-do\nShows your tasks by due date."),
            Line::Thinking("Translating the Usage section."),
        ],
        [
            Line::User("Sort the tasks by due date."),
            Line::Tool("Edit", "src/tasks.py", "-    return items\n+    return sorted(items, key=lambda t: t.due)"),
            Line::Tool("Bash", "python -m pytest -q", "30 passed in 1.42s"),
            Line::Ai("Tasks are now sorted by the nearest due date. All 30 tests passed."),
        ],
    ],
    diffs: [
        &[(DiffKind::Context, "# To-do list"), (DiffKind::Add, "def sort_tasks(items):"), (DiffKind::Add, "    return sorted(items, key=due_date)"), (DiffKind::Skip, "⋯ Large change (0 → 210 lines)")],
        &[(DiffKind::Context, "def show_list(items):"), (DiffKind::Remove, "    print(items)"), (DiffKind::Add, "    for item in sort_tasks(items):"), (DiffKind::Context, "        print(item)")],
        &[(DiffKind::Remove, "(Coming soon)"), (DiffKind::Add, "Tasks are sorted by due date.")],
    ],
    docs: [
        ("plan.md", "# To-do app\n\n## Three screens\n- Left: task list\n- Middle: details\n- Right: calendar\n\n**Start with** adding, completing and sorting by due date."),
        ("notes.md", "# Notes\n\n1. Write dates as YYYY-MM-DD\n2. Redraw only when there is input"),
    ],
    status: " M src/app.py\n?? README.md",
    tasks: ["Decide the data layout", "Create sample data", "Build the list screen", "Test and check the screen"],
    ask: AskWords {
        header: ["Layout", "Outputs"],
        question: ["Which layout should I use?", "Choose what to create with it."],
        first: [("A: Old layout", "The layout used so far"), ("B: New layout", "The one your client asked for")],
        second: [("PDF", ""), ("Excel", "With formulas"), ("Cover letter", "")],
    },
};

/// 会話1本の中身を作る（`i` は何本目か・`n` は塊の数）。
fn detail(w: &Words, i: usize, title: &str, n: usize, last_ms: i64, rich: bool) -> SessionDetail {
    let start = last_ms - (n as i64) * 20_000;
    let tool = |name: &str, summary: &str, body: &str| BlockKind::Tool { name: name.into(), summary: summary.into(), body: body.into() };
    let mut blocks = Vec::with_capacity(n);
    for k in 0..n {
        let seq = k as u64;
        let ms = start + (k as i64) * 20_000;
        let kind = if k == 0 {
            BlockKind::User(w.first.replace("{title}", title))
        } else {
            match (k + i) % 11 {
                0 | 5 => BlockKind::User(w.users[(k / 3 + i) % w.users.len()].to_owned()),
                1 | 2 | 6 | 8 => BlockKind::Assistant(format!(
                    "{}（{}）",
                    w.assistants[(k + i) % w.assistants.len()],
                    k
                )),
                3 | 4 | 7 => {
                    let (name, summary, body) = w.tools[(k + i) % w.tools.len()];
                    tool(name, summary, body)
                }
                9 => BlockKind::Thinking(w.thinking.into()),
                _ => BlockKind::DiffCard { files: 1 + (k % 4) as u32, added: 20 + (k * 13 % 400) as u32, removed: (k * 7 % 40) as u32 },
            }
        };
        blocks.push(Block { seq, ms, kind });
    }
    // 見本の 3 本は、終わりの方を読める流れにする
    if let Some(at) = ENDING_ROWS.iter().position(|r| *r == i) {
        let from = blocks.len().saturating_sub(w.endings[at].len());
        for (block, line) in blocks[from..].iter_mut().zip(w.endings[at]) {
            block.kind = match line {
                Line::User(s) => BlockKind::User(s.into()),
                Line::Ai(s) => BlockKind::Assistant(s.into()),
                Line::Tool(name, summary, body) => tool(name, summary, body),
                Line::Thinking(s) => BlockKind::Thinking(s.into()),
            };
        }
    }
    // 1本目は途中に「答え済みのカード」の見本を混ぜる
    if rich {
        let put = |blocks: &mut Vec<Block>, at: usize, kind: BlockKind| blocks[at].kind = kind;
        put(&mut blocks, 40, BlockKind::Permission(PermCard {
            id: "card-40".into(),
            tool: "Bash".into(),
            detail: "python -m pytest -q".into(),
            session_allow_offered: true,
            answer: Some(PermAnswer::AllowSession),
        }));
        put(&mut blocks, 120, BlockKind::Ask(ask_card(w, "card-120", Some(vec![
            AskAnswer { chosen: vec![1], other: None },
            AskAnswer { chosen: vec![0, 2], other: None },
        ]))));
        put(&mut blocks, 200, BlockKind::Plan(PlanCard { id: "card-200".into(), plan_md: w.plan.into(), answer: Some(PlanAnswer::Approve) }));
        put(&mut blocks, 260, BlockKind::Permission(PermCard {
            id: "card-260".into(),
            tool: "Edit".into(),
            detail: "src/app.py".into(),
            session_allow_offered: false,
            answer: Some(PermAnswer::Deny(w.deny.into())),
        }));
    }
    // 会話の終わりに、状態に合うカード・ボタンを付ける（返事待ちの会話）
    let tail = match i {
        1 => Some(BlockKind::Permission(PermCard {
            id: "card-tail".into(),
            tool: PENDING_TOOL.into(),
            detail: w.pending_command.into(),
            session_allow_offered: true,
            answer: None,
        })),
        2 => Some(BlockKind::Ask(ask_card(w, "card-tail", None))),
        3 => Some(BlockKind::Reply(ReplyButtons {
            id: "card-tail".into(),
            question: w.reply_question.into(),
            options: w.reply_options.iter().map(|s| (*s).to_owned()).collect(),
            sent: None,
        })),
        4 => Some(BlockKind::Plan(PlanCard { id: "card-tail".into(), plan_md: w.plan.into(), answer: None })),
        _ => None,
    };
    if let Some(kind) = tail {
        blocks.push(Block { seq: n as u64, ms: last_ms, kind });
    }

    let handoffs = vec![
        HandoffAction::NewSession(HandoffDraft {
            pc_id: "bravo".into(),
            ai: AiKind::Codex,
            folder: "C:/Users/user2/my-tools".into(),
            model: Some("gpt-5".into()),
            effort: Some("medium".into()),
            permission: PermissionMode::AskEach,
            alias: None,
            confirm_needed: true,
            blocked: None,
        }),
        HandoffAction::OpenOnPc { pc_id: "charlie".into() },
    ];

    if !rich {
        return SessionDetail { blocks, handoffs, ..Default::default() };
    }
    let lines = |at: usize| w.diffs[at].iter().map(|(kind, text)| diff(*kind, text)).collect::<Vec<_>>();
    SessionDetail {
        blocks,
        mid_turn: Default::default(),
        handoffs,
        queued: Vec::new(),
        queued_paused: Vec::new(),
        srv_queued: Vec::new(),
        filling: false,
        front_on_send: false,
        slash: None,
        sug: Vec::new(),
        sug_ai: false,
        sug_why: None,
        more: None,
        model_pick: None,
        cli_qb: false,
        files: vec![
            ChangedFile { path: "src/tasks.py".into(), added: 210, removed: 0, diff: lines(0) },
            ChangedFile { path: "src/app.py".into(), added: 84, removed: 12, diff: lines(1) },
            ChangedFile { path: "README.md".into(), added: 40, removed: 3, diff: lines(2) },
        ],
        docs: w.docs.iter().map(|(title, body)| MdDoc { title: (*title).into(), body: (*body).into() }).collect(),
        terminal: vec![
            TermEntry { command: "python -m pytest -q".into(), output: "..............................\n30 passed in 1.42s".into(), ms: last_ms - 12 * MIN, ok: Some(true) },
            TermEntry { command: "python -m pytest tests/test_tasks.py".into(), output: "collected 3 items\n3 passed in 0.21s".into(), ms: last_ms - 6 * MIN, ok: Some(true) },
            TermEntry { command: "git status --short".into(), output: w.status.into(), ms: last_ms - 2 * MIN, ok: None },
        ],
        context: Some(ContextUsage { used: 118_400, window: Some(200_000), basis: Default::default() }),
        tasks: w.tasks.iter().zip([TaskState::Done, TaskState::Done, TaskState::InProgress, TaskState::Pending]).map(|(text, state)| Task { text: (*text).into(), state }).collect(),
    }
}

/// 選択式の質問の見本（2問・2問目は複数選択）。
fn ask_card(w: &Words, id: &str, answers: Option<Vec<AskAnswer>>) -> AskCard {
    let opts = |list: &[(&str, &str)]| list.iter().map(|(label, description)| AskOption { label: (*label).into(), description: (*description).into() }).collect::<Vec<_>>();
    let a = &w.ask;
    AskCard {
        id: id.into(),
        questions: vec![
            AskQuestion { header: a.header[0].into(), question: a.question[0].into(), options: opts(&a.first), multi: false, allow_other: true },
            AskQuestion { header: a.header[1].into(), question: a.question[1].into(), options: opts(&a.second), multi: true, allow_other: true },
        ],
        answers,
    }
}

fn diff(kind: DiffKind, text: &str) -> DiffLine {
    DiffLine { kind, text: text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_of_fake_data() {
        let m = model(1_796_871_600_000);
        assert_eq!(m.pcs.len(), 2);
        assert_eq!(m.sessions.len(), 20);
        assert_eq!(m.details[BIG_SESSION].blocks.len(), 300);
        assert!(m.sessions.iter().all(|s| m.pc(&s.pc_id).is_some() && m.details.contains_key(&s.id)));
        assert!(m.sessions.iter().any(|s| s.state.needs_reply()));
        // 同じ今なら同じ中身
        assert_eq!(model(5).sessions, model(5).sessions);
    }

    /// 英語の見本は同じ形（本数・塊の数・状態・AI・PC）で、中身に日本語の字が無い。
    #[test]
    fn the_english_sample_has_the_same_shape_and_no_japanese() {
        let (ja, en) = (model(1_796_871_600_000), model_en(1_796_871_600_000));
        for (a, b) in ja.sessions.iter().zip(&en.sessions) {
            assert_eq!((&a.id, &a.pc_id, &a.ai, a.state, a.last_ms), (&b.id, &b.pc_id, &b.ai, b.state, b.last_ms));
            assert_eq!(ja.details[&a.id].blocks.len(), en.details[&b.id].blocks.len());
        }
        let japanese = |s: &str| s.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'));
        let shown = en.sessions.iter().flat_map(|s| [s.title.clone(), s.preview.clone()]).chain(en.pcs.iter().map(|p| p.name.clone()));
        for s in shown.chain(en.details.values().flat_map(|d| d.blocks.iter().map(|b| format!("{:?}", b.kind)))) {
            assert!(!japanese(&s), "{s}");
        }
    }
}
