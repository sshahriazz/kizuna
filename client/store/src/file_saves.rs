//! Files the person downloads to this device (C24; slice 11.1): an
//! attachment's Download, from asking for its link to the file whole in
//! their Downloads folder.
//!
//! - **One at a time per file.** Downloading a file again while it is on
//!   its way does nothing; once it is saved or failed, it starts over.
//! - **Waits for a link** ([`crate::Downloads`]): the engine asks for one
//!   if there is none, and hands the host the download once there is
//!   ([`FileSaves::to_start`]). A file the person may not read fails at
//!   once.
//! - **A link turned away** (the host's read came back not found) is asked
//!   for again once; turned away again, the file isn't available.
//! - **Where it went** is the host's: it picks the folder and a name not
//!   taken there, and says the path it wrote.
//! - Signing out or in forgets them (downloads still going are stopped).
//!
//! **Previews** ([`PreviewStep`]): a file fetched for the system's previewer (Quick Look), into
//! the app's cache rather than Downloads: while it comes, and why it didn't. Nothing is kept
//! for one at rest or shown. A Download comes first: asking for one, and its end, forget a
//! preview's failure, and a preview that fails while the file downloads isn't kept as failed, so
//! the card says how the Download ended.
//!
//! No byte passes through the store.

use std::collections::BTreeMap;

use kizuna_client_core::backend::AttachmentId;

/// Why a download didn't finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SaveFailure {
    /// The person may not read the file now, or it is gone (from the host:
    /// its read came back not found).
    Unavailable,
    /// The server wasn't reached, or the download broke off.
    Unreachable,
    /// The file couldn't be written on this device.
    Unwritable,
}

/// Where a download is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SaveState {
    /// Waiting for its link.
    Waiting,
    /// The host is writing it: `got` bytes so far.
    Saving { got: u64 },
    /// Whole, at `path` on this device.
    Saved { path: String },
    /// Given up on.
    Failed(SaveFailure),
}

/// One file downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSave {
    pub file: AttachmentId,
    /// The name to save it under (the host keeps it unique in its folder).
    pub filename: String,
    pub size_bytes: u64,
    pub state: SaveState,
    /// Its link was turned away once already.
    turned_away: bool,
}

impl FileSave {
    /// On its way: waiting for a link, or being written.
    #[must_use]
    pub fn going(&self) -> bool {
        matches!(self.state, SaveState::Waiting | SaveState::Saving { .. })
    }
}

/// A file fetched for the system's previewer, while there is something to say of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewStep {
    /// On its way: `got` bytes so far.
    Coming { got: u64 },
    /// Given up on.
    Failed(SaveFailure),
}

/// The downloads store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSaves {
    saves: BTreeMap<AttachmentId, FileSave>,
    previews: BTreeMap<AttachmentId, PreviewStep>,
}

impl FileSaves {
    /// `file`'s download, if one was asked for.
    #[must_use]
    pub fn get(&self, file: AttachmentId) -> Option<&FileSave> {
        self.saves.get(&file)
    }

    /// How `file`'s preview stands (none: at rest).
    #[must_use]
    pub fn preview(&self, file: AttachmentId) -> Option<PreviewStep> {
        self.previews.get(&file).copied()
    }

    /// `file`'s preview now stands at `step` (failed while its Download goes on: at rest): true
    /// if that is news.
    pub fn set_preview(&mut self, file: AttachmentId, step: Option<PreviewStep>) -> bool {
        let saving = self.saves.get(&file).is_some_and(FileSave::going);
        let step = step.filter(|s| !(saving && matches!(s, PreviewStep::Failed(_))));
        match step {
            Some(step) => self.previews.insert(file, step) != Some(step),
            None => self.previews.remove(&file).is_some(),
        }
    }

    /// Download `file` (`filename`, `size_bytes`); false if it is on its
    /// way already. One saved or failed before starts over.
    pub fn add(&mut self, file: AttachmentId, filename: String, size_bytes: u64) -> bool {
        if self.saves.get(&file).is_some_and(FileSave::going) {
            return false;
        }
        self.forget_failed_preview(file);
        self.saves.insert(
            file,
            FileSave {
                file,
                filename,
                size_bytes,
                state: SaveState::Waiting,
                turned_away: false,
            },
        );
        true
    }

    fn forget_failed_preview(&mut self, file: AttachmentId) {
        if matches!(self.preview(file), Some(PreviewStep::Failed(_))) {
            self.previews.remove(&file);
        }
    }

    /// The files waiting for a link.
    #[must_use]
    pub fn waiting(&self) -> Vec<AttachmentId> {
        self.saves
            .values()
            .filter(|s| s.state == SaveState::Waiting)
            .map(|s| s.file)
            .collect()
    }

    /// The host starts writing `file`: true if it was waiting.
    pub fn started(&mut self, file: AttachmentId) -> bool {
        match self.saves.get_mut(&file) {
            Some(s) if s.state == SaveState::Waiting => {
                s.state = SaveState::Saving { got: 0 };
                true
            }
            _ => false,
        }
    }

    /// `file` can't be read by the person: true if it was waiting.
    pub fn refused(&mut self, file: AttachmentId) -> bool {
        match self.saves.get_mut(&file) {
            Some(s) if s.state == SaveState::Waiting => {
                s.state = SaveState::Failed(SaveFailure::Unavailable);
                true
            }
            _ => false,
        }
    }

    /// The host has written `got` bytes of `file`: true if that is news.
    pub fn progress(&mut self, file: AttachmentId, got: u64) -> bool {
        match self.saves.get_mut(&file) {
            Some(s) if matches!(s.state, SaveState::Saving { got: before } if before != got) => {
                s.state = SaveState::Saving { got };
                true
            }
            _ => false,
        }
    }

    /// The host finished writing `file`: at `path`, or why not. A link
    /// turned away (the read came back not found: [`SaveFailure::Unavailable`])
    /// for the first time waits for a new one ([`What::AskAgain`]).
    pub fn finished(&mut self, file: AttachmentId, result: Result<String, SaveFailure>) -> What {
        let Some(s) = self
            .saves
            .get_mut(&file)
            .filter(|s| matches!(s.state, SaveState::Saving { .. }))
        else {
            return What::Nothing;
        };
        match result {
            Ok(path) => s.state = SaveState::Saved { path },
            Err(SaveFailure::Unavailable) if !s.turned_away => {
                s.turned_away = true;
                s.state = SaveState::Waiting;
                return What::AskAgain;
            }
            Err(why) => s.state = SaveState::Failed(why),
        }
        self.forget_failed_preview(file);
        What::Changed
    }

    /// Forgets `file`'s download, as it stood (one being written is to
    /// stop).
    pub fn remove(&mut self, file: AttachmentId) -> Option<FileSave> {
        self.saves.remove(&file)
    }

    /// Forgets them all; the files still being written (their streams are
    /// to stop).
    pub fn clear(&mut self) -> Vec<AttachmentId> {
        let writing = self
            .saves
            .values()
            .filter(|s| matches!(s.state, SaveState::Saving { .. }))
            .map(|s| s.file)
            .collect();
        *self = Self::default();
        writing
    }
}

/// What a finished download changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// It wasn't being written (forgotten meanwhile): unheard.
    Nothing,
    /// Saved, or given up on.
    Changed,
    /// Its link was turned away: ask for a new one, then start again.
    AskAgain,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_id as id;

    #[test]
    fn a_download_waits_for_its_link_then_saves() {
        let mut s = FileSaves::default();
        assert!(s.add(id("cat"), "cat.png".into(), 10));
        assert!(!s.add(id("cat"), "cat.png".into(), 10), "on its way");
        assert_eq!(s.waiting(), [id("cat")]);
        assert!(s.started(id("cat")));
        assert!(!s.started(id("cat")));
        assert!(s.waiting().is_empty());
        assert!(s.progress(id("cat"), 4));
        assert!(!s.progress(id("cat"), 4), "no news");
        let saved = s.finished(id("cat"), Ok("/d/cat.png".into()));
        assert_eq!(saved, What::Changed);
        assert_eq!(
            s.get(id("cat")).map(|f| &f.state),
            Some(&SaveState::Saved {
                path: "/d/cat.png".into()
            })
        );
        assert!(s.add(id("cat"), "cat.png".into(), 10), "again, once saved");
    }

    #[test]
    fn a_preview_is_kept_while_there_is_something_to_say() {
        let mut s = FileSaves::default();
        let coming = Some(PreviewStep::Coming { got: 3 });
        let failed = Some(PreviewStep::Failed(SaveFailure::Unreachable));
        assert!(s.set_preview(id("cat"), coming));
        assert!(!s.set_preview(id("cat"), coming), "no news");
        s.add(id("cat"), "cat.png".into(), 10);
        assert_eq!(s.preview(id("cat")), coming, "still on its way");
        s.remove(id("cat"));
        assert!(s.set_preview(id("cat"), failed));
        s.add(id("cat"), "cat.png".into(), 10);
        assert_eq!(s.preview(id("cat")), None, "Download starts over");
        assert!(!s.set_preview(id("cat"), None));
    }

    #[test]
    fn a_preview_failing_while_the_file_downloads_never_hides_how_that_ends() {
        let coming = Some(PreviewStep::Coming { got: 3 });
        let failed = Some(PreviewStep::Failed(SaveFailure::Unreachable));
        let ends = [Ok("/d/cat.png".to_owned()), Err(SaveFailure::Unwritable)];
        for end in ends {
            // The preview fails first, then the Download ends.
            let mut s = FileSaves::default();
            s.set_preview(id("cat"), coming);
            s.add(id("cat"), "cat.png".into(), 10);
            assert!(s.set_preview(id("cat"), failed), "no longer on its way");
            assert_eq!(s.preview(id("cat")), None);
            s.started(id("cat"));
            assert_eq!(s.finished(id("cat"), end.clone()), What::Changed);
            assert_eq!(s.preview(id("cat")), None);

            // The Download ends first; a preview asked for since may fail and say so.
            s.set_preview(id("cat"), coming);
            assert!(s.set_preview(id("cat"), failed));
            assert_eq!(s.preview(id("cat")), failed);
        }
    }

    #[test]
    fn a_link_turned_away_is_asked_for_again_once() {
        let mut s = FileSaves::default();
        s.add(id("cat"), "cat.png".into(), 10);
        s.started(id("cat"));
        let gone = Err(SaveFailure::Unavailable);
        assert_eq!(s.finished(id("cat"), gone.clone()), What::AskAgain);
        assert_eq!(s.waiting(), [id("cat")]);
        s.started(id("cat"));
        assert_eq!(s.finished(id("cat"), gone), What::Changed);
        assert_eq!(
            s.get(id("cat")).map(|f| &f.state),
            Some(&SaveState::Failed(SaveFailure::Unavailable))
        );
        assert_eq!(s.finished(id("cat"), Ok("/x".into())), What::Nothing);
    }

    #[test]
    fn a_refused_file_fails_and_signing_out_stops_the_rest() {
        let mut s = FileSaves::default();
        s.add(id("cat"), "cat.png".into(), 10);
        s.add(id("dog"), "dog.png".into(), 10);
        assert!(s.refused(id("cat")));
        assert!(!s.refused(id("cat")), "failed already");
        s.started(id("dog"));
        let unwritable = Err(SaveFailure::Unwritable);
        assert_eq!(s.clear(), [id("dog")]);
        assert_eq!(s.finished(id("dog"), unwritable), What::Nothing);
        assert_eq!(s, FileSaves::default());
    }
}
