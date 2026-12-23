//! Files downloaded to this device (C24; slice 11.1): an attachment's
//! Download. The store (`kizuna-client-store`'s `FileSaves`) keeps where
//! each is; links come from the download links store, asked for here
//! when there is none; the host writes the file
//! ([`Effect::SaveFile`]), saying how far it got and how it ended.
//!
//! **Only with a server.** The simulation has no download endpoint, so a
//! download there fails at once as the server not reached.

use kizuna_client_core::backend::{AttachmentId, Moment, Refusal};
use kizuna_client_store::{FileSaves, PreviewStep, SaveFailure, SaveFinished};

use crate::output::LinkPath;
use crate::{Effect, Engine, Outcome, Topic};

impl Engine {
    /// The files downloaded to this device ([`Topic::FileSaves`]).
    #[must_use]
    pub fn file_saves(&self) -> &FileSaves {
        &self.media.saves
    }

    /// [`crate::MediaIntent::SaveFile`].
    pub(crate) fn save_file(
        &mut self,
        file: AttachmentId,
        filename: String,
        size_bytes: u64,
        now: Moment,
    ) -> Outcome {
        if self.account.is_none() && self.live {
            return Outcome::Refused(Refusal::NotSignedIn);
        }
        if !self.media.saves.add(file, filename, size_bytes) {
            return Outcome::Unchanged;
        }
        self.topics.mark(Topic::FileSaves);
        if !self.live {
            // No endpoint to read it from.
            self.media.saves.started(file);
            self.media
                .saves
                .finished(file, Err(SaveFailure::Unreachable));
            return Outcome::Done;
        }
        self.saves_go(true, now);
        Outcome::Done
    }

    /// [`crate::MediaIntent::SaveFinished`].
    pub(crate) fn save_finished(
        &mut self,
        file: AttachmentId,
        result: Result<String, SaveFailure>,
        now: Moment,
    ) -> Outcome {
        match self.media.saves.finished(file, result) {
            SaveFinished::Nothing => Outcome::Unchanged,
            SaveFinished::Changed => self.saves_changed(true),
            SaveFinished::AskAgain => {
                // Its link was turned away: a new one, once.
                if self.media.downloads.failed(file) {
                    self.topics.mark(Topic::Downloads);
                }
                self.topics.mark(Topic::FileSaves);
                self.saves_go(true, now);
                Outcome::Done
            }
        }
    }

    /// [`crate::MediaIntent::ForgetSave`].
    pub(crate) fn forget_save(&mut self, file: AttachmentId) -> Outcome {
        let Some(save) = self.media.saves.remove(file) else {
            return Outcome::Unchanged;
        };
        if save.going() {
            self.effects.push(Effect::StopSave { file });
        }
        self.saves_changed(true)
    }

    /// [`crate::MediaIntent::PreviewStands`].
    pub(crate) fn preview_stands(
        &mut self,
        file: AttachmentId,
        step: Option<PreviewStep>,
    ) -> Outcome {
        let changed = self.media.saves.set_preview(file, step);
        self.saves_changed(changed)
    }

    /// The downloads waiting for a link: those with one start, those
    /// refused fail, those whose link is on its way wait; the rest have
    /// theirs asked for (`ask`), or, after an answer that brought none,
    /// fail as the server not reached.
    pub(crate) fn saves_go(&mut self, ask: bool, now: Moment) {
        let waiting = self.media.saves.waiting();
        if waiting.is_empty() {
            return;
        }
        let mut changed = false;
        let mut asking = Vec::new();
        for file in waiting {
            let downloads = &self.media.downloads;
            if downloads.refused(file) {
                changed |= self.media.saves.refused(file);
                continue;
            }
            let Some(path) = downloads.link(file, now).map(str::to_owned) else {
                if ask {
                    asking.push(file);
                } else if !downloads.asking(file) {
                    self.media.saves.started(file);
                    self.media
                        .saves
                        .finished(file, Err(SaveFailure::Unreachable));
                    changed = true;
                }
                continue;
            };
            if !self.media.saves.started(file) {
                continue;
            }
            changed = true;
            let Some(save) = self.media.saves.get(file) else {
                continue;
            };
            self.effects.push(Effect::SaveFile {
                file,
                path: LinkPath(path),
                filename: save.filename.clone(),
                size_bytes: save.size_bytes,
            });
        }
        if !asking.is_empty() {
            self.show_files(&asking, now);
        }
        self.saves_changed(changed);
    }

    /// The downloads changed if `changed`.
    pub(crate) fn saves_changed(&mut self, changed: bool) -> Outcome {
        if changed {
            self.topics.mark(Topic::FileSaves);
        }
        crate::done(changed)
    }

    /// Forgets the downloads (signed out, or someone else signed in): those
    /// being written stop.
    pub(crate) fn forget_saves(&mut self) {
        if *self.file_saves() == FileSaves::default() {
            return;
        }
        for file in self.media.saves.clear() {
            self.effects.push(Effect::StopSave { file });
        }
        self.topics.mark(Topic::FileSaves);
    }
}
