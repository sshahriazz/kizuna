//! Settings → Privacy (slices 14.1 and 14.2; the sample's page): the person's data export
//! (asked for, prepared by the server, downloadable for a week) and deleting their account
//! (after 30 days, undoable until then), from their data requests as the server last said
//! them (`compliance.fetch_data_requests`, kept current by `data_request_updated`).
//!
//! **Deleting is refused while they own workspaces others are in** (the owner's rule,
//! 2026-12-08): the workspaces this device knows they own, with someone else in them, are
//! named before they ask, with what to do first. The server checks again and has the last
//! word (its refusal names them too).

use std::sync::Arc;

use kizuna_client_core::backend::compliance::{
    DataRequestKind, DataRequestStatus, ExportFailure, limits,
};
use kizuna_client_core::backend::{DataRequest, DataRequestId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::ExportDownload;

use super::{Loading, words};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::channel::dates::Date;

/// What the privacy page reads beyond the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct PrivacyArgs {
    /// The wall clock's minute, as Unix ms (an export expires, a grace period ends).
    pub now_ms: i64,
    pub calendar: Arc<Calendar>,
}

/// The newest export, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Export {
    /// None asked for (or none listed).
    None,
    /// Being prepared: the button waits.
    Preparing,
    /// Ready to download until a day ("until 15 December"), this big ("12.4 MB").
    Ready {
        id: DataRequestId,
        until: String,
        size: String,
        /// Its download to this device, if one was started.
        download: Option<Download>,
    },
    /// It couldn't be prepared, or it expired: the words, then ask again.
    Again(&'static str),
}

/// A ready export's download to this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Download {
    /// Coming down: how far, in thousandths of the whole, and in words ("4.1 MB of 12.4 MB").
    Downloading { permille: u16, said: String },
    /// Saved: "Saved (12.4 MB)."
    Saved(String),
    /// It didn't come down: why.
    Failed(&'static str),
}

/// Deleting the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erasure {
    /// Not asked for: the button, unless `owner_first` says why not yet.
    None,
    /// Asked for: deleted on a day, undoable until then.
    Scheduled {
        /// "Your account will be deleted on 7 January 2027. Until then you can undo this here."
        words: String,
        undoable: bool,
    },
}

/// The privacy page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyModel {
    pub state: Loading,
    pub error: Option<String>,
    pub export: Export,
    pub erasure: Erasure,
    /// Workspaces they own that others are in, by name: deleting waits for each to be handed
    /// over. The words to show: the contract's, naming them.
    pub owner_first: Option<String>,
    /// The deletion question's body (the day it would happen, from now).
    pub delete_body: String,
}

impl ViewModel for PrivacyModel {
    type Args = PrivacyArgs;

    fn topics(_: &Engine, _: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Connection,
            Topic::Account,
            Topic::People,
            Topic::Workspaces,
            Topic::DataRequests,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.data_requests();
        let state = if store.loaded() {
            Loading::Ready
        } else if store.error().is_some() && !store.fetching() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        let newest = |kind| store.requests().iter().find(|r| r.kind == kind);
        let export = newest(DataRequestKind::Export).map_or(Export::None, |r| {
            export(r, store.download(r.id), args.now_ms, &args.calendar)
        });
        let erasure = newest(DataRequestKind::Erasure)
            .filter(|r| r.status == DataRequestStatus::Scheduled)
            .map_or(Erasure::None, |r| Erasure::Scheduled {
                words: scheduled(r.grace_ends_at_ms.unwrap_or(r.due_at_ms), &args.calendar),
                undoable: r.undoable(args.now_ms),
            });
        let me = engine.me();
        let owned: Vec<&str> = engine
            .workspaces()
            .list()
            .iter()
            .filter(|w| Some(w.owner_id) == me && w.member_count > 1)
            .map(|w| w.name.as_str())
            .collect();
        let grace_ms = limits::GRACE_DAYS * DAY_MS;
        Self {
            state,
            error: store.error().map(str::to_owned),
            export,
            erasure,
            owner_first: (!owned.is_empty()).then(|| limits::owner_first(&owned)),
            delete_body: format!(
                "Your account, messages and files will be deleted on {}. Until then you can undo this here.",
                day(args.now_ms.saturating_add(grace_ms), &args.calendar)
            ),
        }
    }
}

const DAY_MS: i64 = 86_400_000;

/// The confirmation the deletion dialog asks for, as typed: "To confirm, type “delete my
/// account”."
#[must_use]
pub fn confirm_line() -> String {
    format!(
        "To confirm, type \u{201c}{}\u{201d}.",
        limits::CONFIRM_WORDS
    )
}

/// The words for "delete my account" typed so far: the delete button works once they match.
#[must_use]
pub fn confirms(typed: &str) -> bool {
    limits::confirms(typed)
}

/// "7 January 2027", in the person's calendar.
#[must_use]
pub fn day(at_ms: i64, calendar: &Calendar) -> String {
    let date = Date::of_day(calendar.day(at_ms));
    calendar.words.day_month(date, true)
}

/// A size in words: "820 KB", "12.4 MB", "1.2 GB".
#[must_use]
pub fn size(bytes: u64) -> String {
    const KB: u64 = 1_000;
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    let tenths = |unit: u64, name: &str| {
        let t = bytes.saturating_mul(10) / unit;
        format!("{}.{} {name}", t / 10, t % 10)
    };
    if bytes < KB {
        format!("{bytes} bytes")
    } else if bytes < MB {
        format!("{} KB", bytes / KB)
    } else if bytes < GB {
        tenths(MB, "MB")
    } else {
        tenths(GB, "GB")
    }
}

/// A download `received` bytes along of `total`.
fn downloading(received: u64, total: u64) -> Download {
    let received = received.min(total);
    let permille = received
        .saturating_mul(1000)
        .checked_div(total)
        .map_or(0, |p| u16::try_from(p).unwrap_or(1000));
    Download::Downloading {
        permille,
        said: words::downloaded_of(&size(received), &size(total)),
    }
}

fn scheduled(at_ms: i64, calendar: &Calendar) -> String {
    format!(
        "Your account will be deleted on {}. Until then you can undo this here.",
        day(at_ms, calendar)
    )
}

fn export(
    request: &DataRequest,
    download: Option<ExportDownload>,
    now_ms: i64,
    calendar: &Calendar,
) -> Export {
    match request.status {
        DataRequestStatus::Preparing => Export::Preparing,
        DataRequestStatus::Ready if request.downloadable(now_ms) => Export::Ready {
            id: request.id,
            until: format!(
                "until {}",
                day(request.download_expires_at_ms.unwrap_or(now_ms), calendar)
            ),
            size: size(request.size_bytes),
            download: download.map(|d| match d {
                ExportDownload::Downloading { received } => {
                    downloading(received, request.size_bytes)
                }
                ExportDownload::Saved { bytes } => {
                    Download::Saved(format!("Saved ({}).", size(bytes)))
                }
                ExportDownload::Failed(why) => Download::Failed(ExportFailure::message(why)),
            }),
        },
        DataRequestStatus::Failed => Export::Again(words::EXPORT_FAILED),
        DataRequestStatus::Ready | DataRequestStatus::Expired => {
            Export::Again(words::EXPORT_EXPIRED)
        }
        // An erasure's states: never an export's.
        DataRequestStatus::Scheduled
        | DataRequestStatus::Cancelled
        | DataRequestStatus::Completed => Export::None,
    }
}

#[cfg(test)]
mod download_tests {
    use super::{Download, downloading};

    #[test]
    fn a_download_says_how_far_it_is() {
        assert_eq!(
            downloading(250_000, 1_000_000),
            Download::Downloading {
                permille: 250,
                said: "250 KB of 1.0 MB".into(),
            }
        );
        let done = downloading(9, 4);
        assert!(matches!(done, Download::Downloading { permille: 1000, .. }));
        let empty = downloading(0, 0);
        assert!(matches!(empty, Download::Downloading { permille: 0, .. }));
    }
}
