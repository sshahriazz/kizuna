//! The engine's uploads, run off the UI thread (C24, slice 11.1). Each
//! [`Effect::Upload`](kizuna_client_engine::Effect::Upload) opens its file
//! and streams it on a thread of its own
//! (`kizuna_client_host_native::media::upload`: never whole in memory); a
//! GPUI task looks in on it a few times a second, handing the engine how
//! far it got ([`MediaIntent::UploadProgress`], at most that often) and,
//! once, how it ended ([`MediaIntent::UploadFinished`]). What happens next
//! (again, begun again, given up) is the engine's.
//! [`Effect::StopUpload`](kizuna_client_engine::Effect::StopUpload) sets
//! its stop flag: the stream breaks off and its end goes unheard. The
//! files the app itself makes to send are [`made_files`]'s.

mod made_files;

use std::collections::BTreeMap;
use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use gpui::Context;
use kizuna_client_core::backend::media::{MediaFile, TransferFailure, UploadTicket};
use kizuna_client_engine::{Intent, MediaIntent};
use kizuna_client_store::UploadId;

pub use made_files::{MadeFile, MadeFiles, MadeFor, Making};

use crate::{Session, log_warn};

/// How often a running upload is looked in on (how far it got, whether it
/// ended).
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// The uploads streaming now, by the engine's id.
#[derive(Default)]
pub(crate) struct Transfers {
    running: BTreeMap<UploadId, Arc<Shared>>,
    /// Where the files the app makes to send go, if anywhere.
    made: Option<MadeFiles>,
}

/// What a stream's thread and the session share.
#[derive(Default)]
struct Shared {
    /// Set to break the stream off.
    stop: AtomicBool,
    /// Bytes gone so far.
    sent: AtomicU64,
}

type Ended = Result<MediaFile, TransferFailure>;

impl Session {
    /// Streams `upload`'s file at `source` (`size_bytes` long) to the
    /// server with `ticket`, on a thread of its own. One of the same id
    /// still streaming is stopped first.
    pub(crate) fn start_upload(
        &mut self,
        upload: UploadId,
        source: String,
        ticket: UploadTicket,
        size_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.stop_upload(upload);
        let shared = Arc::new(Shared::default());
        self.transfers.running.insert(upload, Arc::clone(&shared));
        let (end, ended) = mpsc::channel::<Ended>();
        let base = self.host.base_url.clone();
        let theirs = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name(format!("kizuna-upload-{}", upload.get()))
            .spawn(move || {
                let result = stream(base.as_deref(), &source, &ticket, size_bytes, &theirs);
                // The session may be gone, or the upload stopped: unheard.
                let _ = end.send(result);
            });
        if let Err(e) = spawned {
            // `end` went with the closure: the look below finds `ended`
            // disconnected and ends it as the server not reached.
            log_warn(&format!("starting an upload: {e}"));
        }
        cx.spawn(async move |this, cx| {
            let mut told = 0;
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                let result = match ended.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Err(TransferFailure::unreachable())),
                };
                let sent = shared.sent.load(Ordering::Relaxed);
                let done = result.is_some();
                let went = this.update(cx, |s, cx| {
                    let intent = match result {
                        Some(result) => {
                            s.transfers.forget(upload, &shared);
                            MediaIntent::UploadFinished { upload, result }
                        }
                        None if sent != told => MediaIntent::UploadProgress { upload, sent },
                        None => return,
                    };
                    s.handle(Intent::Media(intent), cx);
                });
                if went.is_err() {
                    // The session is gone: so is whoever wanted it.
                    shared.stop.store(true, Ordering::Relaxed);
                }
                if done || went.is_err() {
                    return;
                }
                told = sent;
            }
        })
        .detach();
    }

    /// Stops streaming `upload`, if it is: it breaks off, its end unheard.
    pub(crate) fn stop_upload(&mut self, upload: UploadId) {
        if let Some(shared) = self.transfers.running.remove(&upload) {
            shared.stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Transfers {
    /// Forgets `upload` if it is still the stream `shared` (not one begun
    /// again since).
    fn forget(&mut self, upload: UploadId, shared: &Arc<Shared>) {
        if self
            .running
            .get(&upload)
            .is_some_and(|running| Arc::ptr_eq(running, shared))
        {
            self.running.remove(&upload);
        }
    }
}

/// Streams the file at `source` to the server at `base` (blocking): a file
/// that isn't there, or isn't `size_bytes` long any more, can't go.
fn stream(
    base: Option<&str>,
    source: &str,
    ticket: &UploadTicket,
    size_bytes: u64,
    shared: &Shared,
) -> Ended {
    let Some(base) = base else {
        return Err(TransferFailure::unreachable());
    };
    let file = File::open(source).map_err(|_| TransferFailure::unreadable())?;
    let same = file.metadata().is_ok_and(|m| m.len() == size_bytes);
    if !same {
        return Err(TransferFailure::unreadable());
    }
    kizuna_client_host_native::media::upload(base, ticket, file, size_bytes, &shared.stop, |sent| {
        shared.sent.store(sent, Ordering::Relaxed)
    })
}
