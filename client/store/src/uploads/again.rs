//! Uploads that ended, and those going again: the host's stream ended
//! (in, or why not), what waited is due, and Retry.

use std::time::Duration;

use kizuna_client_core::backend::Moment;
use kizuna_client_core::backend::media::{
    MediaFile, Next, TICKET_MARGIN_MS, TransferFailure, limits,
};

use super::{BEGINS_MAX, UploadId, UploadState, UploadStep, Uploads};

impl Uploads {
    /// The host's stream of `id` ended at `now`: the file the server
    /// answered with, or why not.
    pub fn finished(
        &mut self,
        id: UploadId,
        result: Result<MediaFile, TransferFailure>,
        now: Moment,
    ) -> Vec<UploadStep> {
        let Some((of, ticket, begun_at)) = self.get(id).and_then(|u| match &u.state {
            UploadState::Sending {
                ticket, begun_at, ..
            } => Some((u.of.clone(), ticket.clone(), *begun_at)),
            _ => None,
        }) else {
            return Vec::new();
        };
        let failure = match result {
            Ok(file) => return self.uploaded(id, of, file),
            Err(failure) => failure,
        };
        let begins = self.get(id).map_or(0, |u| u.begins);
        match failure.next() {
            Next::Again(wait) => {
                let at = now + wait;
                if at < good_until(begun_at) {
                    let ticket = Some((ticket, begun_at));
                    self.set(id, UploadState::Again { at, ticket });
                    Vec::new()
                } else {
                    // Its token runs out first: begun again then.
                    self.set(id, UploadState::Again { at, ticket: None });
                    vec![UploadStep::Cancel(ticket.file)]
                }
            }
            Next::BeginAgain if begins < BEGINS_MAX => {
                vec![UploadStep::Cancel(ticket.file), UploadStep::Begin(id)]
            }
            Next::BeginAgain => {
                let mut steps = vec![UploadStep::Cancel(ticket.file)];
                steps.extend(self.fail(id, &failure.message));
                steps
            }
            Next::GiveUp => self.fail(id, &failure.message),
        }
    }

    /// Uploads waiting to go again whose time has come, at `now`.
    pub fn due(&mut self, now: Moment) -> Vec<UploadStep> {
        let mut steps = Vec::new();
        for u in &mut self.list {
            let UploadState::Again { at, ticket } = &u.state else {
                continue;
            };
            if *at > now {
                continue;
            }
            match ticket.clone() {
                Some((ticket, begun_at)) => {
                    u.state = UploadState::Sending {
                        ticket,
                        begun_at,
                        sent: 0,
                    };
                    steps.push(UploadStep::Send(u.id));
                }
                None => steps.push(UploadStep::Begin(u.id)),
            }
        }
        steps
    }

    /// Retry: `id`, given up on, is begun again.
    pub fn retry(&mut self, id: UploadId) -> Vec<UploadStep> {
        match self.get_mut(id) {
            Some(u) if matches!(u.state, UploadState::Failed(_)) => {
                u.begins = 0;
                vec![UploadStep::Begin(id)]
            }
            _ => Vec::new(),
        }
    }
}

/// A ticket begun at `begun_at` is sent only before this: its token's
/// life less a margin for the clocks and the way there.
fn good_until(begun_at: Moment) -> Moment {
    let ms = limits::UPLOAD_TOKEN_MS.saturating_sub(TICKET_MARGIN_MS);
    begun_at + Duration::from_millis(u64::try_from(ms).unwrap_or(0))
}
