//! 通知の入り切り（設定画面のスイッチ）。トーストを出す担当を包んで、切ってある間は出さない。
//! bridge は触らない＝`main.rs` が `Bridge::from_store` へ渡す担当をこれで包む（旗は `UiState::notify_flag`）。

use crate::bridge::notify::Toaster;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct GatedToaster {
    inner: Arc<dyn Toaster>,
    on: Arc<AtomicBool>,
}

impl GatedToaster {
    pub fn new(inner: Arc<dyn Toaster>, on: Arc<AtomicBool>) -> Self {
        Self { inner, on }
    }
}

impl Toaster for GatedToaster {
    fn show(&self, title: &str, body: &str) {
        if self.on.load(Ordering::Relaxed) {
            self.inner.show(title, body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Rec(Mutex<Vec<String>>);
    impl Toaster for Rec {
        fn show(&self, title: &str, _: &str) {
            self.0.lock().unwrap().push(title.to_owned());
        }
    }

    #[test]
    fn toasts_only_while_switched_on() {
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let flag = Arc::new(AtomicBool::new(true));
        let g = GatedToaster::new(rec.clone(), flag.clone());
        g.show("a", "");
        flag.store(false, Ordering::Relaxed);
        g.show("b", "");
        flag.store(true, Ordering::Relaxed);
        g.show("c", "");
        assert_eq!(*rec.0.lock().unwrap(), vec!["a".to_owned(), "c".to_owned()]);
    }
}
