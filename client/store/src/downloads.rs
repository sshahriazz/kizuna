//! Where to read files now (C24; slice 11.1): the download links the
//! server gave (`media.authorize_downloads`), by file, while they last,
//! and the files the person may not read.
//!
//! - **Asked for what shows.** Views say which files they show; those
//!   without a good link, not on their way and not refused are asked for
//!   together, up to the contract's `DOWNLOADS_MAX` at a time.
//! - **Good for less than they last.** A link is used only until its
//!   token's life (the contract's `DOWNLOAD_TOKEN_MS`) less a margin,
//!   counted from when it was asked for: on this device's clock, never
//!   the server's. Past that it is asked for again.
//! - **Refused** files (not the person's to read, or not ready) are not
//!   asked for again until signing in again.
//! - **A link that didn't work** (the host's read was turned away) is
//!   asked for again once; turned away again, the file is refused.
//! - Signing out or in forgets them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kizuna_client_core::backend::media::{LINK_MARGIN_MS, limits};
use kizuna_client_core::backend::{
    AttachmentId, BackendError, CommandId, MediaReply, Moment, Reply,
};

/// A link given, and until when it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Granted {
    /// The download endpoint's path with its token (secret).
    path: String,
    until: Moment,
}

/// The download links store.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Downloads {
    links: BTreeMap<AttachmentId, Granted>,
    /// Asks on their way: what each asks for, and when it went.
    asking: BTreeMap<CommandId, (Vec<AttachmentId>, Moment)>,
    refused: BTreeSet<AttachmentId>,
    /// Their link was turned away once.
    turned_away: BTreeSet<AttachmentId>,
}

// The links carry tokens: counted, never shown.
impl std::fmt::Debug for Downloads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Downloads")
            .field("links", &self.links.len())
            .field("asking", &self.asking)
            .field("refused", &self.refused)
            .field("turned_away", &self.turned_away)
            .finish()
    }
}

impl Downloads {
    /// Where to read `file` at `now` (the path to append to the server's
    /// address), while its link is good.
    #[must_use]
    pub fn link(&self, file: AttachmentId, now: Moment) -> Option<&str> {
        self.links
            .get(&file)
            .filter(|g| now < g.until)
            .map(|g| g.path.as_str())
    }

    /// Whether anything is known of `file`'s link: one was given (good or
    /// not now), or the file was refused. Until then a picture of it waits
    /// for its link before it is read.
    #[must_use]
    pub fn known(&self, file: AttachmentId) -> bool {
        self.links.contains_key(&file) || self.refused.contains(&file)
    }

    /// The person may not read `file` (or it isn't ready).
    #[must_use]
    pub fn refused(&self, file: AttachmentId) -> bool {
        self.refused.contains(&file)
    }

    /// Every link good at `now`, by file (for the host's readers off the
    /// UI thread).
    pub fn good(&self, now: Moment) -> impl Iterator<Item = (AttachmentId, &str)> {
        self.links
            .iter()
            .filter(move |(_, g)| now < g.until)
            .map(|(file, g)| (*file, g.path.as_str()))
    }

    /// Every link good at `now`, by file, with when it stops being used.
    pub fn good_until(&self, now: Moment) -> impl Iterator<Item = (AttachmentId, &str, Moment)> {
        self.links
            .iter()
            .filter(move |(_, g)| now < g.until)
            .map(|(file, g)| (*file, g.path.as_str(), g.until))
    }

    /// Every file refused.
    pub fn refused_files(&self) -> impl Iterator<Item = AttachmentId> + '_ {
        self.refused.iter().copied()
    }

    /// A link for `file` is on its way.
    #[must_use]
    pub fn asking(&self, file: AttachmentId) -> bool {
        self.asking.values().any(|(files, _)| files.contains(&file))
    }

    /// Of `files` (those shown), the ones to ask links for at `now`: no
    /// good link, none on its way, not refused; each once, in batches the
    /// server takes.
    #[must_use]
    pub fn to_ask(&self, files: &[AttachmentId], now: Moment) -> Vec<Vec<AttachmentId>> {
        let mut seen = BTreeSet::new();
        let wanted: Vec<AttachmentId> = files
            .iter()
            .copied()
            .filter(|f| seen.insert(*f))
            .filter(|f| self.link(*f, now).is_none() && !self.refused(*f) && !self.asking(*f))
            .collect();
        wanted
            .chunks(limits::DOWNLOADS_MAX)
            .map(<[AttachmentId]>::to_vec)
            .collect()
    }

    /// The links for `files` were asked for as command `id` at `now`.
    pub fn asked(&mut self, id: CommandId, files: Vec<AttachmentId>, now: Moment) {
        self.asking.insert(id, (files, now));
    }

    /// The server's answer to command `id`; true if a file's link or
    /// refusal changed (a failed ask only ends: what shows asks again).
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some((_, asked_at)) = self.asking.remove(&id) else {
            return false;
        };
        let Ok(Reply::Media(MediaReply::DownloadLinks(given))) = result else {
            return true;
        };
        let until = asked_at + good_for();
        for link in &given.links {
            let path = link.path.clone();
            self.links.insert(link.file, Granted { path, until });
        }
        for file in &given.refused {
            self.links.remove(file);
            self.refused.insert(*file);
        }
        true
    }

    /// The host's read of `file` with its link was turned away: asked for
    /// again once, refused after that. True if anything changed.
    pub fn failed(&mut self, file: AttachmentId) -> bool {
        if self.links.remove(&file).is_none() {
            return false;
        }
        if !self.turned_away.insert(file) {
            self.refused.insert(file);
        }
        true
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// How long a link is used after it was asked for: its token's life less
/// a margin for the clocks and the way there.
fn good_for() -> Duration {
    let ms = limits::DOWNLOAD_TOKEN_MS.saturating_sub(LINK_MARGIN_MS);
    Duration::from_millis(u64::try_from(ms).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::media::{DownloadLink, DownloadLinks, download_path};
    use kizuna_client_core::backend::{ApiError, ErrorCode};

    use super::*;
    use crate::test_id as id;

    fn at(ms: u64) -> Moment {
        Moment::from_millis(ms)
    }

    fn links(given: &[&str], refused: &[&str]) -> Result<Reply, BackendError> {
        let link = |f: &&str| DownloadLink {
            file: id(f),
            path: format!("{}?token=t", download_path(id(f))),
            expires_at_ms: 1,
        };
        Ok(Reply::Media(MediaReply::DownloadLinks(DownloadLinks {
            links: given.iter().map(link).collect(),
            refused: refused.iter().map(|f| id(f)).collect(),
        })))
    }

    #[test]
    fn links_are_asked_for_what_shows_and_used_while_good() {
        let mut d = Downloads::default();
        let shown = [id("cat"), id("dog"), id("cat")];
        assert_eq!(d.to_ask(&shown, at(0)), [vec![id("cat"), id("dog")]]);
        d.asked(1, vec![id("cat"), id("dog")], at(0));
        assert!(d.asking(id("cat")));
        assert!(d.to_ask(&shown, at(0)).is_empty(), "on their way");
        assert!(d.replied(1, &links(&["cat"], &["dog"])));
        let cat = format!("{}?token=t", download_path(id("cat")));
        assert_eq!(d.link(id("cat"), at(1)), Some(cat.as_str()));
        assert!(d.refused(id("dog")) && d.link(id("dog"), at(1)).is_none());
        assert!(d.to_ask(&shown, at(1)).is_empty());
        let good: Vec<_> = d.good(at(1)).collect();
        assert_eq!(good, [(id("cat"), cat.as_str())]);
        assert_eq!(d.refused_files().collect::<Vec<_>>(), [id("dog")]);
        // Good until its life less the margin, from when it was asked.
        let end = at(u64::try_from(limits::DOWNLOAD_TOKEN_MS - LINK_MARGIN_MS).unwrap_or(0));
        assert!(d.link(id("cat"), end - Duration::from_millis(1)).is_some());
        assert!(d.link(id("cat"), end).is_none());
        assert_eq!(d.to_ask(&shown, end), [vec![id("cat")]]);
        // A failed ask only ends.
        d.asked(2, vec![id("cat")], end);
        let down: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Unavailable, "down").into());
        assert!(d.replied(2, &down));
        assert!(!d.replied(2, &down), "answered once");
        assert_eq!(d.to_ask(&shown, end), [vec![id("cat")]]);
    }

    #[test]
    fn asks_go_in_batches_the_server_takes() {
        let d = Downloads::default();
        let many: Vec<AttachmentId> = (0..=limits::DOWNLOADS_MAX)
            .map(|n| kizuna_client_core::backend::Id::from_u128(n as u128 + 1))
            .collect();
        let batches = d.to_ask(&many, at(0));
        let sizes: Vec<usize> = batches.iter().map(Vec::len).collect();
        assert_eq!(sizes, [limits::DOWNLOADS_MAX, 1]);
    }

    #[test]
    fn a_link_turned_away_is_asked_for_again_once() {
        let mut d = Downloads::default();
        d.asked(1, vec![id("cat")], at(0));
        d.replied(1, &links(&["cat"], &[]));
        assert!(d.failed(id("cat")));
        assert!(!d.failed(id("cat")), "no link to fail");
        assert!(!d.refused(id("cat")));
        d.asked(2, vec![id("cat")], at(1));
        d.replied(2, &links(&["cat"], &[]));
        assert!(d.failed(id("cat")));
        assert!(d.refused(id("cat")));
        assert!(!format!("{d:?}").contains("token"), "tokens never shown");
        d.clear();
        assert_eq!(d, Downloads::default());
    }
}
