//! A channel's files (C24; slice 11.4, the details panel's Files): the
//! files sent in each channel asked for, newest first, of one kind
//! (images, videos, audio, the rest, or all), a page at a time.
//!
//! - Fetched (`media.fetch_channel_files`) when shown; another kind starts
//!   over, and a fetch still on its way is superseded.
//! - A message posted there adds its files, one deleted takes its files
//!   away: the panel shows what the server would list.
//! - Every channel shown is fetched again (its first page) on every
//!   signed-in connection: nothing pushes a file sent while away.
//! - Forgotten once nothing shows them ([`ChannelFiles::forget`]), so a
//!   reconnect fetches one channel's, not every one ever looked at; signing
//!   out or in forgets them all.

use std::collections::BTreeMap;

use kizuna_client_core::backend::media::{ChannelFile, ChannelFilesQuery, FileKind};
use kizuna_client_core::backend::{
    AttachmentId, BackendError, ChannelId, ChatMessage, CommandId, MediaReply, MessageId, Push,
    Reply,
};

/// One channel's files as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    kind: FileKind,
    files: Vec<ChannelFile>,
    /// Where the next page starts; `None`: no more (or not loaded).
    next: Option<AttachmentId>,
    loaded: bool,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the files are as they were before).
    error: Option<String>,
}

/// The channel files store: by channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelFiles {
    by_channel: BTreeMap<ChannelId, Shown>,
}

impl ChannelFiles {
    /// `channel`'s files as shown, newest first.
    #[must_use]
    pub fn files(&self, channel: ChannelId) -> &[ChannelFile] {
        self.by_channel.get(&channel).map_or(&[], |s| &s.files)
    }

    /// The kind shown for `channel`, once asked for.
    #[must_use]
    pub fn kind(&self, channel: ChannelId) -> Option<FileKind> {
        self.by_channel.get(&channel).map(|s| s.kind)
    }

    /// The server has answered a fetch of `channel` since signing in (or
    /// since its kind changed).
    #[must_use]
    pub fn loaded(&self, channel: ChannelId) -> bool {
        self.by_channel.get(&channel).is_some_and(|s| s.loaded)
    }

    /// A fetch of `channel` is on its way.
    #[must_use]
    pub fn fetching(&self, channel: ChannelId) -> bool {
        self.by_channel
            .get(&channel)
            .is_some_and(|s| s.fetching.is_some())
    }

    /// Why the last fetch of `channel` failed, if it did.
    #[must_use]
    pub fn error(&self, channel: ChannelId) -> Option<&str> {
        self.by_channel.get(&channel)?.error.as_deref()
    }

    /// The query for `channel`'s next page, if there is one.
    #[must_use]
    pub fn next_page(&self, channel: ChannelId) -> Option<ChannelFilesQuery> {
        let shown = self.by_channel.get(&channel)?;
        Some(ChannelFilesQuery {
            before: Some(shown.next?),
            ..ChannelFilesQuery::first(channel, shown.kind)
        })
    }

    /// Every channel asked for, with its first page's query (fetched
    /// again on reconnecting).
    #[must_use]
    pub fn first_pages(&self) -> Vec<ChannelFilesQuery> {
        self.by_channel
            .iter()
            .map(|(channel, s)| ChannelFilesQuery::first(*channel, s.kind))
            .collect()
    }

    /// Fetch `id` of `query` went; true if anything shown changed (loading
    /// shows, or another kind starts over).
    pub fn asked(&mut self, id: CommandId, query: &ChannelFilesQuery) -> bool {
        let next = query.before.is_some();
        let fresh = || Shown {
            kind: query.kind,
            files: Vec::new(),
            next: None,
            loaded: false,
            fetching: None,
            error: None,
        };
        let shown = self.by_channel.entry(query.channel).or_insert_with(fresh);
        let restart = shown.kind != query.kind;
        if restart {
            *shown = fresh();
        }
        let loading = shown.fetching.replace((id, next)).is_none();
        restart || loading
    }

    /// The server's answer to command `id`; the channel whose files
    /// changed, if any.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<ChannelId> {
        let (channel, shown) = self
            .by_channel
            .iter_mut()
            .find(|(_, s)| s.fetching.is_some_and(|(f, _)| f == id))?;
        let next_page = shown.fetching.is_some_and(|(_, n)| n);
        shown.fetching = None;
        match result {
            Ok(Reply::Media(MediaReply::ChannelFiles(page))) => {
                if !next_page {
                    shown.files.clear();
                }
                let have: Vec<AttachmentId> = shown.files.iter().map(|f| f.file.id).collect();
                shown.files.extend(
                    page.files
                        .iter()
                        .filter(|f| !have.contains(&f.file.id))
                        .cloned(),
                );
                shown.next = page.next_before;
                shown.loaded = true;
                shown.error = None;
            }
            Err(e) => shown.error = Some(e.message().to_owned()),
            Ok(_) => {}
        }
        Some(*channel)
    }

    /// Something the server pushed; the channel whose files it changed, if
    /// any.
    pub fn pushed(&mut self, push: &Push) -> Option<ChannelId> {
        match push {
            Push::MessagePosted(message, _) => self.posted(message),
            Push::MessageDeleted(gone) => self.deleted(gone.channel, gone.message),
            _ => None,
        }
    }

    /// `message`'s files of the kind shown, each at its place (newest
    /// upload first, the server's order); one older than what is loaded
    /// comes with its page.
    fn posted(&mut self, message: &ChatMessage) -> Option<ChannelId> {
        let shown = self.by_channel.get_mut(&message.channel_id)?;
        if !shown.loaded {
            return None;
        }
        let mut changed = false;
        for file in &message.attachments {
            if !shown.kind.takes(&file.content_type)
                || shown.files.iter().any(|f| f.file.id == file.id)
            {
                continue;
            }
            let at = shown.files.partition_point(|f| f.file.id > file.id);
            if at == shown.files.len() && shown.next.is_some() {
                continue;
            }
            let sent = ChannelFile {
                file: file.clone(),
                message: message.id,
                author: message.author_id,
                sent_at_ms: message.created_at_ms,
            };
            shown.files.insert(at, sent);
            changed = true;
        }
        changed.then_some(message.channel_id)
    }

    /// A message's files go with it.
    fn deleted(&mut self, channel: ChannelId, message: MessageId) -> Option<ChannelId> {
        let shown = self.by_channel.get_mut(&channel)?;
        let before = shown.files.len();
        shown.files.retain(|f| f.message != message);
        (shown.files.len() != before).then_some(channel)
    }

    /// Nothing shows `channel`'s files now: forgotten, their fetch with
    /// them. True if any were kept.
    pub fn forget(&mut self, channel: ChannelId) -> bool {
        self.by_channel.remove(&channel).is_some()
    }

    /// Forgets them (signed out, or someone else signed in); the channels
    /// that had any.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        std::mem::take(&mut self.by_channel).into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::media::{ChannelFilesPage, FileState, MediaFile};
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;
    use crate::test_id as id;

    fn sent(name: &str) -> ChannelFile {
        ChannelFile {
            file: MediaFile {
                id: id(name),
                channel: Some(id("general")),
                state: FileState::Ready,
                filename: name.into(),
                content_type: "image/png".into(),
                size_bytes: 1,
                width: 1,
                height: 1,
                duration_ms: 0,
                blurhash: String::new(),
                preview: None,
                preview_of: None,
                picture: None,
            },
            message: id("m"),
            author: id("ada"),
            sent_at_ms: 1,
        }
    }

    fn page(names: &[&str], next: Option<&str>) -> Result<Reply, BackendError> {
        Ok(Reply::Media(MediaReply::ChannelFiles(ChannelFilesPage {
            files: names.iter().map(|n| sent(n)).collect(),
            next_before: next.map(id),
        })))
    }

    fn names(f: &ChannelFiles) -> Vec<String> {
        f.files(id("general"))
            .iter()
            .map(|c| c.file.filename.clone())
            .collect()
    }

    #[test]
    fn a_channels_files_come_a_page_at_a_time() {
        let mut f = ChannelFiles::default();
        let general = id("general");
        let first = ChannelFilesQuery::first(general, FileKind::Images);
        assert!(f.asked(1, &first));
        assert!(f.fetching(general) && !f.loaded(general));
        assert_eq!(f.replied(1, &page(&["c", "b"], Some("b"))), Some(general));
        assert_eq!(names(&f), ["c", "b"]);
        let more = f.next_page(general).unwrap_or_else(|| panic!("more"));
        assert_eq!(more.before, Some(id("b")));
        assert_eq!(more.kind, FileKind::Images);
        assert!(f.asked(2, &more));
        f.replied(2, &page(&["b", "a"], None));
        assert_eq!(names(&f), ["c", "b", "a"], "each once");
        assert!(f.next_page(general).is_none());
        assert_eq!(f.first_pages(), std::slice::from_ref(&first));

        // A failed fetch keeps them and says why.
        f.asked(3, &first);
        let down: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Unavailable, "down").into());
        assert_eq!(f.replied(3, &down), Some(general));
        assert_eq!(f.error(general), Some("down"));
        assert_eq!(names(&f), ["c", "b", "a"]);
        assert_eq!(f.replied(3, &down), None, "answered once");

        // Another kind starts over; the fetch it superseded is ignored.
        f.asked(4, &first);
        assert!(f.asked(5, &ChannelFilesQuery::first(general, FileKind::Audio)));
        assert!(names(&f).is_empty() && !f.loaded(general));
        assert_eq!(f.replied(4, &page(&["x"], None)), None);
        assert_eq!(f.clear(), [general]);
        assert_eq!(f, ChannelFiles::default());
    }

    #[test]
    fn a_message_brings_its_files_and_takes_them_with_it() {
        use kizuna_client_core::backend::{MessageGone, MessageKind};
        let general = id("general");
        let mut f = ChannelFiles::default();
        f.asked(1, &ChannelFilesQuery::first(general, FileKind::Images));
        let with = |message: &str, files: &[(&str, &str)]| {
            let mut m = ChatMessage::new(
                general,
                id(message),
                9,
                id("ada"),
                MessageKind::Text(String::new().into()),
                5,
            );
            m.attachments = files
                .iter()
                .map(|(name, kind)| MediaFile {
                    content_type: (*kind).into(),
                    ..sent(name).file
                })
                .collect();
            Push::MessagePosted(Box::new(m), None)
        };
        let new = with("m2", &[("d", "image/png"), ("e", "application/pdf")]);
        assert_eq!(f.pushed(&new), None, "not loaded: its page has them");
        f.replied(1, &page(&["c", "b"], Some("b")));
        assert_eq!(f.pushed(&new), Some(general));
        assert_eq!(names(&f), ["d", "c", "b"], "of the kind shown");
        assert_eq!(f.pushed(&new), None, "each once");
        // Uploaded long before it was sent: at its place, or with its page.
        assert_eq!(f.pushed(&with("m3", &[("a", "image/png")])), None);

        let gone = |message: &str| {
            Push::MessageDeleted(MessageGone {
                channel: general,
                message: id(message),
            })
        };
        assert_eq!(f.pushed(&gone("m2")), Some(general));
        assert_eq!(names(&f), ["c", "b"], "its message was deleted");
        assert_eq!(f.pushed(&gone("m9")), None);

        // Nothing shows them: a reconnect asks for nothing.
        assert!(f.forget(general));
        assert!(!f.forget(general) && f.first_pages().is_empty());
    }
}
