//! Work that blocks for long (the browser sign-in waits up to ten minutes) on a thread of its
//! own, waited for without holding one of GPUI's executor threads (ported from v1's
//! `off_thread`, features/onboarding/src/live.rs).

use std::sync::{Arc, Mutex};

use gpui::AsyncApp;

use crate::timing::WORKER_POLL;

/// Runs `work` on a thread named `name` and waits for its answer, looking every
/// [`WORKER_POLL`]. `None`: the thread couldn't start, or `work` panicked.
pub async fn off_thread<T: Send + 'static>(
    cx: &mut AsyncApp,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let slot = Arc::new(Mutex::new(None));
    let out = Arc::clone(&slot);
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let answer = work();
            if let Ok(mut slot) = out.lock() {
                *slot = Some(answer);
            }
        })
        .ok()?;
    loop {
        // The thread has dropped its handle: it finished (or panicked) before the look below.
        let finished = Arc::strong_count(&slot) == 1;
        if let Some(answer) = slot.lock().ok()?.take() {
            return Some(answer);
        }
        if finished {
            return None;
        }
        cx.background_executor().timer(WORKER_POLL).await;
    }
}
