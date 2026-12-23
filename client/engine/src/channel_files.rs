//! A channel's files on screen (C24; the details panel's Files): fetched a
//! page at a time, kept in step with the messages pushed while shown, and
//! forgotten once nothing shows them.

use kizuna_client_core::backend::media::{ChannelFilesQuery, FileKind};
use kizuna_client_core::backend::{ChannelId, CommandId, Moment, Push};

use crate::{Engine, Outcome, Topic, requests};

impl Engine {
    /// [`crate::MediaIntent::FetchChannelFiles`].
    pub(crate) fn show_channel_files(
        &mut self,
        channel: ChannelId,
        kind: FileKind,
        now: Moment,
    ) -> Outcome {
        let query = ChannelFilesQuery::first(channel, kind);
        Outcome::Sent(self.fetch_channel_files(&query, now))
    }

    /// [`crate::MediaIntent::FetchMoreChannelFiles`].
    pub(crate) fn more_channel_files(&mut self, channel: ChannelId, now: Moment) -> Outcome {
        match self.media.files.next_page(channel) {
            Some(query) if !self.media.files.fetching(channel) => {
                Outcome::Sent(self.fetch_channel_files(&query, now))
            }
            _ => Outcome::Unchanged,
        }
    }

    /// [`crate::MediaIntent::ForgetChannelFiles`].
    pub(crate) fn forget_channel_files(&mut self, channel: ChannelId) -> Outcome {
        let changed = self.media.files.forget(channel);
        if changed {
            self.topics.mark(Topic::ChannelFiles(channel));
        }
        crate::done(changed)
    }

    /// Sends `media.fetch_channel_files` for `query`; its id.
    fn fetch_channel_files(&mut self, query: &ChannelFilesQuery, now: Moment) -> CommandId {
        let id = self.send(requests::channel_files(query.clone()), now);
        if self.media.files.asked(id, query) {
            self.topics.mark(Topic::ChannelFiles(query.channel));
        }
        id
    }

    /// A message posted or deleted changes the files of its channel, if
    /// they are shown.
    pub(crate) fn media_pushed(&mut self, push: &Push) {
        if let Some(channel) = self.media.files.pushed(push) {
            self.topics.mark(Topic::ChannelFiles(channel));
        }
    }

    /// A signed-in connection opened: the files shown start from their
    /// first page again (nothing pushes a file sent while away).
    pub(crate) fn media_welcomed(&mut self, now: Moment) {
        for query in self.media.files.first_pages() {
            self.fetch_channel_files(&query, now);
        }
    }
}
