//! 「連携」（この PC とつなぐ・スマホを連携・ほかの PC をつなぐ・外出先でも使う）の、画面の外の担当。
//! - 画面（`ui::pairing`）は頼み（`Request`）を積むだけ。ここが人の押した時だけ動かす（勝手に連携のウィンドウを出さない・鍵を作らない）。
//! - 登録は `enroll`（`Enroller`）へ、スマホの QR のウィンドウはサーバーの `pair-qr` へ。連携キーは画面にも記録にも出さない。
//! - 様子（サーバーが入っているか・スマホが連携してあるか・Tailscale）は、連携の欄が見えている間だけ裏で調べる（どれも読むだけ）。

use crate::enroll::{Done, Enroller, Job};
use crate::model::Model;
use crate::ui::UiState;
use pc_core::enroll::{self, LocalServer, Outcome, Qr, Report};
use pc_core::i18n::{t, tf};
use pc_core::store::{PcStore, StoreError};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// 様子を調べ直す間（欄が見えている間だけ）。
pub const PROBE_EVERY: Duration = Duration::from_secs(8);

/// Tailscale の公式の入手ページ（画面はリンクの確認を通して開く）。
pub const TAILSCALE_URL: &str = "https://tailscale.com/download";

/// 裏で調べた様子。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    /// この PC にサーバーが入っている。
    pub server: bool,
    /// スマホが 1 台でも連携してある。
    pub phone: bool,
    /// Tailscale がつながっている。
    pub tailscale: bool,
}

/// 画面が積む頼み。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// この PC とつなぐ。
    ThisPc,
    /// スマホを連携（サーバーに QR のウィンドウを出させる）。
    Phone,
    /// ほかの PC の一覧を出す（ssh の設定を読むだけ）。
    Hosts,
    /// 選んだ PC をつなぐ。
    Connect(Vec<String>),
}

/// 画面の「連携」の欄が読む物（`main` が入れる）。
#[derive(Debug, Clone, Default)]
pub struct View {
    /// この PC のサーバーの id（登録の一覧にこの id があれば、この PC はつないである）。
    pub own_id: Option<String>,
    /// まだ調べていなければ None。
    pub status: Option<Status>,
    pub busy_pc: bool,
    pub busy_phone: bool,
    /// それぞれの結果の行（字・成功か）。
    pub pc_note: Option<(String, bool)>,
    pub phone_note: Option<(String, bool)>,
    /// ほかの PC の候補（ssh の設定の Host の名前・選んだか）。まだ出していなければ None。
    pub hosts: Option<Vec<(String, bool)>>,
    /// この PC の鍵がサーバーの一覧から取り消されている（登録は残っていても、つなぎ直せるようにボタンを出す）。
    pub key_gone: bool,
}

impl View {
    /// この PC はつないであるか。
    pub fn this_pc(&self, model: &Model) -> bool {
        !self.key_gone && self.own_id.as_deref().is_some_and(|own| model.pcs.iter().any(|p| p.id == own))
    }

    /// ほかの PC をつないであるか。
    pub fn other_pcs(&self, model: &Model) -> bool {
        model.pcs.iter().any(|p| self.own_id.as_deref() != Some(p.id.as_str()))
    }
}

/// 登録が 0 台の起動で出す物。
pub enum FirstStart {
    /// 公開のビルド: 「はじめに」の画面（見本の会話は出さない）。
    Welcome,
    /// 自分用のビルド: 見本のデータ（今まで通り）。
    Sample,
}

pub fn first_start(public: bool) -> FirstStart {
    if public { FirstStart::Welcome } else { FirstStart::Sample }
}

/// QR のウィンドウを頼んだ結果の字。
pub fn phone_note(q: Qr) -> (String, bool) {
    let key = match q {
        Qr::Shown => return (t("pair.phone_shown").to_owned(), true),
        Qr::NotInstalled => t("pair.no_server"),
        Qr::NotRunning => t("pair.phone_not_running"),
        Qr::Old => t("pair.server_old"),
        Qr::Failed => t("pair.phone_fail"),
    };
    (key.to_owned(), false)
}

/// 「この PC とつなぐ」の結果の字。
pub fn this_pc_note(result: &Result<Report, String>) -> (String, bool) {
    match result {
        Ok(r) => match r.entries.first().map(|e| &e.outcome) {
            Some(Outcome::Enrolled { .. }) => (t("pair.pc_done").to_owned(), true),
            Some(Outcome::Already { .. }) => (t("pair.pc_already").to_owned(), true),
            Some(Outcome::Failed(why)) => (tf("pair.pc_fail", &[("why", why)]), false),
            _ => (t("pair.server_old").to_owned(), false),
        },
        Err(why) => (tf("pair.pc_fail", &[("why", why)]), false),
    }
}

/// 登録の 1 回が終わった時の画面の直し。返り値は帯に出す 1 行（あれば）。
pub fn finish(done: &Done, ui: &mut UiState) -> Option<(String, bool)> {
    if done.job == Job::ThisPc {
        ui.pairing.busy_pc = false;
        if done.result.as_ref().is_ok_and(|r| r.entries.iter().any(|e| matches!(e.outcome, Outcome::Enrolled { .. } | Outcome::Already { .. }))) {
            ui.pairing.key_gone = false;
        }
        let note = this_pc_note(&done.result);
        ui.pairing.pc_note = Some(note.clone());
        return Some(note);
    }
    None
}

/// 登録の置き場の開き方（`enroll::Setup::open_store` と同じ物）。
type OpenStore = dyn Fn() -> Result<PcStore, StoreError> + Send + Sync;

/// 裏の仕事を持つ担当。
pub struct Pairing {
    server: Arc<dyn LocalServer>,
    tailscale: Arc<dyn Fn() -> bool + Send + Sync>,
    wake: Arc<dyn Fn() + Send + Sync>,
    status_rx: Option<Receiver<(Status, bool)>>,
    /// この PC の id と登録の置き場の開き方（`drive` が入れる）と、登録の鍵が一覧から取り消されているか。
    own: Option<(String, Arc<OpenStore>)>,
    key_gone: bool,
    probed_at: Option<Instant>,
    phone_rx: Option<Receiver<Qr>>,
}

impl Pairing {
    pub fn new(server: Arc<dyn LocalServer>, tailscale: Arc<dyn Fn() -> bool + Send + Sync>, wake: Arc<dyn Fn() + Send + Sync>) -> Pairing {
        Pairing { server, tailscale, wake, status_rx: None, own: None, key_gone: false, probed_at: None, phone_rx: None }
    }

    /// 欄が見えている間に呼ぶ: 間をあけて裏で調べ直す。
    pub fn refresh(&mut self, now: Instant) {
        if self.status_rx.is_some() || self.probed_at.is_some_and(|at| now.duration_since(at) < PROBE_EVERY) {
            return;
        }
        self.probed_at = Some(now);
        let (tx, rx) = channel();
        let (server, tailscale, wake) = (self.server.clone(), self.tailscale.clone(), self.wake.clone());
        let own = self.own.clone();
        let spawned = std::thread::Builder::new().name("tact-pairing".into()).spawn(move || {
            let installed = server.installed();
            let gone = installed
                && own.is_some_and(|(id, open)| open().and_then(|s| s.list()).is_ok_and(|mine| enroll::revoked_here(server.as_ref(), &mine, &id)));
            let _ = tx.send((Status { server: installed, phone: enroll::phone_linked(server.as_ref()), tailscale: tailscale() }, gone));
            wake();
        });
        if spawned.is_ok() {
            self.status_rx = Some(rx);
        }
    }

    pub fn poll_status(&mut self) -> Option<Status> {
        let got = self.status_rx.as_ref()?.try_recv();
        if matches!(got, Err(TryRecvError::Empty)) {
            return None;
        }
        self.status_rx = None;
        got.ok().map(|(status, gone)| {
            self.key_gone = gone;
            status
        })
    }

    pub fn poll_phone(&mut self) -> Option<Qr> {
        let got = self.phone_rx.as_ref()?.try_recv();
        if matches!(got, Err(TryRecvError::Empty)) {
            return None;
        }
        self.phone_rx = None;
        Some(got.unwrap_or(Qr::Failed))
    }

    fn start_phone(&mut self) -> bool {
        if self.phone_rx.is_some() {
            return false;
        }
        let (tx, rx) = channel();
        let (server, wake) = (self.server.clone(), self.wake.clone());
        let spawned = std::thread::Builder::new().name("tact-pair-qr".into()).spawn(move || {
            let _ = tx.send(enroll::show_pair_qr(server.as_ref()));
            wake();
        });
        if spawned.is_ok() {
            self.phone_rx = Some(rx);
        }
        self.phone_rx.is_some()
    }

    /// 画面の頼みを 1 つ受ける。試しの起動（`Enroller::hold`）では、本物のサーバーに何も頼まず訳を出す。
    pub fn request(&mut self, req: Request, ui: &mut UiState, enroller: &mut Enroller) {
        let held = enroller.hold().map(|h| (h.text().to_owned(), false));
        match req {
            Request::Hosts => {
                ui.pairing.hosts = Some(enroller.setup().candidates().into_iter().map(|h| (h, false)).collect());
            }
            Request::Phone => match held {
                Some(h) => ui.pairing.phone_note = Some(h),
                None => {
                    ui.pairing.phone_note = None;
                    ui.pairing.busy_phone = self.start_phone() || ui.pairing.busy_phone;
                }
            },
            Request::ThisPc => match held {
                Some(h) => ui.pairing.pc_note = Some(h),
                None => {
                    if enroller.start_job(Job::ThisPc, Vec::new(), true) {
                        (ui.pairing.busy_pc, ui.pairing.pc_note) = (true, None);
                    } else {
                        ui.pairing.pc_note = Some((t("set.enroll_busy").to_owned(), false));
                    }
                }
            },
            Request::Connect(hosts) => match held {
                Some(h) => ui.refuse(h.0),
                None => {
                    if !enroller.start_job(Job::Selected(hosts), ui.enroll_declined(), true) {
                        ui.refuse(t("set.enroll_busy").to_owned());
                    }
                }
            },
        }
    }

    /// 毎フレーム呼ぶ: 終わった仕事を画面へ入れ、欄が見えていれば（`shown`）様子を調べ直し、積まれた頼みを動かす。変わったら true。
    pub fn drive(&mut self, ui: &mut UiState, enroller: &mut Enroller, shown: bool, now: Instant) -> bool {
        let mut changed = false;
        if shown {
            self.own = ui.pairing.own_id.clone().map(|id| (id, enroller.setup().open_store.clone()));
            self.refresh(now);
        }
        if let Some(s) = self.poll_status() {
            ui.pairing.status = Some(s);
            ui.pairing.key_gone = self.key_gone;
            changed = true;
        }
        if let Some(q) = self.poll_phone() {
            ui.pairing.busy_phone = false;
            ui.pairing.phone_note = Some(phone_note(q));
            changed = true;
        }
        for r in ui.take_pairing_requests() {
            self.request(r, ui, enroller);
            changed = true;
        }
        changed
    }
}
