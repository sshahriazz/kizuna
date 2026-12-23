//! Pictures put to use (slice 11.5): once a new profile picture or
//! workspace icon is in, the engine puts it on the profile or the
//! workspace ([`super::UploadStep::Use`]) and says which command did
//! ([`Uploads::using`]). If the server refuses that, the picture is kept
//! here with the server's words ([`Uploads::unused`]), so the screen that
//! chose it can say so and try again ([`Uploads::use_again`]), or drop it
//! ([`Uploads::forget_unused`]); a new picture for the same replaces it.

use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_core::backend::{AttachmentId, BackendError, CommandId, Reply};

use super::Uploads;

/// A picture uploaded that the server wouldn't put to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unused {
    pub of: PictureFor,
    pub file: AttachmentId,
    /// The server's words.
    pub why: String,
}

impl Uploads {
    /// Picture `file` is being put to use for `of` by command `command`.
    pub fn using(&mut self, command: CommandId, of: PictureFor, file: AttachmentId) {
        self.unused.retain(|u| u.of != of);
        self.using.push((command, of, file));
    }

    /// The answer to command `id`: true if it put a picture to use (kept
    /// as unused if it was refused).
    pub fn use_replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some(at) = self.using.iter().position(|(c, ..)| *c == id) else {
            return false;
        };
        let (_, of, file) = self.using.remove(at);
        if let Err(e) = result {
            self.unused.push(Unused {
                of,
                file,
                why: e.message().to_owned(),
            });
        }
        true
    }

    /// `of`'s picture the server wouldn't put to use, if any.
    #[must_use]
    pub fn unused(&self, of: PictureFor) -> Option<&Unused> {
        self.unused.iter().find(|u| u.of == of)
    }

    /// The picture being put to use for `of` now, if any.
    #[must_use]
    pub fn putting(&self, of: PictureFor) -> Option<AttachmentId> {
        self.using
            .iter()
            .rev()
            .find(|(_, o, _)| *o == of)
            .map(|(.., file)| *file)
    }

    /// Forgets `of`'s unused picture (Remove picture): whether there was one.
    pub fn forget_unused(&mut self, of: PictureFor) -> bool {
        let before = self.unused.len();
        self.unused.retain(|u| u.of != of);
        self.unused.len() != before
    }

    /// Takes `of`'s unused picture, to put it to use again.
    pub fn use_again(&mut self, of: PictureFor) -> Option<AttachmentId> {
        let at = self.unused.iter().position(|u| u.of == of)?;
        Some(self.unused.remove(at).file)
    }
}
