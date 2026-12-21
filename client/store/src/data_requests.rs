//! The person's data-subject requests (C25; slices 14.1 and 14.2; the
//! catalog's `DataRequest`, in the catalog's compliance store): their
//! exports and account deletions, newest first, as the server last said
//! them, and each export's download to this device.
//!
//! - Fetched (`compliance.fetch_data_requests`) when Privacy shows, and
//!   again on every signed-in connection not resumed once it has been.
//! - A request's answer (asked for, undone) and a pushed change
//!   (`compliance.data_request_updated`: an export ready, failed or
//!   expired; a deletion asked for or undone on another device) replace
//!   it in place.
//! - **Downloads** are the host's: it streams a ready export's archive
//!   into the file the person chose, never whole in memory. One at a time
//!   per export; how the last one went stays until the next.
//! - Signing out or in forgets them; downloads under way are stopped.

use std::collections::BTreeMap;

use kizuna_client_core::backend::compliance::ExportFailure;
use kizuna_client_core::backend::{
    BackendError, CommandId, CompliancePush, ComplianceReply, DataRequest, DataRequestId, Push,
    Reply,
};

/// An export's download to this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportDownload {
    /// The host is streaming it: this many bytes are in so far.
    Downloading { received: u64 },
    /// Saved where the person chose: this many bytes.
    Saved { bytes: u64 },
    /// It didn't come down: why.
    Failed(ExportFailure),
}

/// The data requests store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataRequests {
    /// Newest first.
    requests: Vec<DataRequest>,
    loaded: bool,
    /// The fetch on its way, if any.
    fetching: Option<CommandId>,
    /// The last fetch failed (the requests are as they were before).
    error: Option<String>,
    downloads: BTreeMap<DataRequestId, ExportDownload>,
}

impl DataRequests {
    /// The person's requests, newest first.
    #[must_use]
    pub fn requests(&self) -> &[DataRequest] {
        &self.requests
    }

    /// Request `id`, if known.
    #[must_use]
    pub fn get(&self, id: DataRequestId) -> Option<&DataRequest> {
        self.requests.iter().find(|r| r.id == id)
    }

    /// The server has answered a fetch since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// A fetch is on its way.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// They were asked for since signing in: fetched again on reconnecting.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.loaded || self.fetching.is_some() || self.error.is_some()
    }

    /// How export `request`'s download to this device went, if it was
    /// downloaded.
    #[must_use]
    pub fn download(&self, request: DataRequestId) -> Option<ExportDownload> {
        self.downloads.get(&request).copied()
    }

    /// Fetch `id` went; true if loading shows.
    pub fn asked(&mut self, id: CommandId) -> bool {
        self.fetching.replace(id).is_none()
    }

    /// The server's answer to command `id`; true if the requests changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let fetch = self.fetching == Some(id);
        if fetch {
            self.fetching = None;
        }
        match result {
            Ok(Reply::Compliance(ComplianceReply::Request(r))) => {
                self.upsert(r.clone());
                true
            }
            Ok(Reply::Compliance(ComplianceReply::Requests(all))) if fetch => {
                self.requests.clone_from(all);
                self.sort();
                self.loaded = true;
                self.error = None;
                true
            }
            Err(e) if fetch => {
                self.error = Some(e.message().to_owned());
                true
            }
            _ => fetch,
        }
    }

    /// What the server pushed; true if a request changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::Compliance(CompliancePush::DataRequestUpdated(r)) = push else {
            return false;
        };
        if self.get(r.id) == Some(r) {
            return false;
        }
        self.upsert(r.clone());
        true
    }

    /// `r` as the server says it now, in its place.
    fn upsert(&mut self, r: DataRequest) {
        match self.requests.iter_mut().find(|known| known.id == r.id) {
            Some(known) => *known = r,
            None => self.requests.push(r),
        }
        self.sort();
    }

    /// Newest first, as the server lists them.
    fn sort(&mut self) {
        self.requests
            .sort_by_key(|r| std::cmp::Reverse((r.requested_at_ms, r.id)));
    }

    /// The host began downloading export `request`; false if a download
    /// of it is already under way.
    pub fn download_started(&mut self, request: DataRequestId) -> bool {
        let running = self.downloading(request);
        if !running {
            self.downloads
                .insert(request, ExportDownload::Downloading { received: 0 });
        }
        !running
    }

    /// Whether export `request` is being downloaded now.
    fn downloading(&self, request: DataRequestId) -> bool {
        matches!(
            self.download(request),
            Some(ExportDownload::Downloading { .. })
        )
    }

    /// The host's download of `request` has `received` bytes so far; true if that is news
    /// (one under way, further along than it was).
    pub fn download_progress(&mut self, request: DataRequestId, received: u64) -> bool {
        match self.downloads.get_mut(&request) {
            Some(ExportDownload::Downloading { received: had }) if *had < received => {
                *had = received;
                true
            }
            _ => false,
        }
    }

    /// The host's download of `request` ended: the bytes saved, or why
    /// not. True if one was under way.
    pub fn download_finished(
        &mut self,
        request: DataRequestId,
        result: Result<u64, ExportFailure>,
    ) -> bool {
        if !self.downloading(request) {
            return false;
        }
        let ended = match result {
            Ok(bytes) => ExportDownload::Saved { bytes },
            Err(why) => ExportDownload::Failed(why),
        };
        self.downloads.insert(request, ended);
        true
    }

    /// Forgets them (signed out, or someone else signed in): whether
    /// anything was known, and the downloads under way, to stop.
    pub fn clear(&mut self) -> (bool, Vec<DataRequestId>) {
        let known = *self != Self::default();
        let running = self
            .downloads
            .iter()
            .filter(|(_, d)| matches!(d, ExportDownload::Downloading { .. }))
            .map(|(r, _)| *r)
            .collect();
        *self = Self::default();
        (known, running)
    }
}

#[cfg(test)]
mod tests;
