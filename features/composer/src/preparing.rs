//! A file given to the composer, looked at before it uploads: whether it can go, and its preview.
//! All of it blocks, so none of it runs on the UI thread ([`super::files`] sees to that).

use std::path::Path;

use gpui::Context;
use kizuna_client_core::backend::media::limits::{SIZE_MAX, TOO_LARGE};
use kizuna_client_engine::{MadePreview, MediaIntent};
use kizuna_client_view::composer::words;
use kizuna_session::{
    ChannelId, Intent, MadeFile, MadeFor, Making, Outcome, PreviewDraft, Session,
};
use kizuna_ui_kit::media::thumbnail;

/// Why a file given doesn't go in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LeftOut {
    Folder,
    /// Gone, or not this person's to read: its name.
    Unreadable(String),
    /// The contract's rule it breaks.
    Refused(String),
    /// No room for it in the message.
    NoRoom,
}

/// What is said about the files left out, each reason once: `None` when all went in.
pub(crate) fn said(left_out: &[LeftOut]) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut unreadable: Vec<String> = Vec::new();
    for why in left_out {
        let line = match why {
            LeftOut::Folder => words::NO_FOLDERS.to_owned(),
            LeftOut::Refused(why) => why.clone(),
            LeftOut::NoRoom => words::NO_MORE_FILES.to_owned(),
            LeftOut::Unreadable(name) => {
                unreadable.push(name.clone());
                continue;
            }
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if !unreadable.is_empty() {
        lines.push(words::unreadable(&unreadable));
    }
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// A file as the engine takes it: where it is, its name, its size and its preview. The files
/// made for it (a pasted picture's own, the preview's) are deleted with it, unless the engine
/// takes it.
#[derive(Debug)]
pub(crate) struct Ready {
    source: String,
    filename: String,
    size_bytes: u64,
    preview: Option<(MadeFile, PreviewDraft)>,
    /// The file itself, where it was made here: a picture pasted.
    pasted: Option<MadeFile>,
}

impl Ready {
    /// Hands it to the engine as one of `channel`'s files: it begins uploading.
    pub(crate) fn attach(
        self,
        channel: ChannelId,
        session: &mut Session,
        cx: &mut Context<Session>,
    ) -> Result<(), LeftOut> {
        let preview = self.preview.as_ref().map(|(file, draft)| MadePreview {
            source: file.path().to_string_lossy().into_owned(),
            draft: draft.clone(),
        });
        let attach = MediaIntent::AttachFile {
            channel,
            source: self.source,
            filename: self.filename,
            size_bytes: self.size_bytes,
            preview,
            made_here: self.pasted.is_some(),
        };
        if let Outcome::Refused(why) = session.handle(Intent::Media(attach), cx) {
            return Err(LeftOut::Refused(why.message().to_owned()));
        }
        let made = self.pasted.into_iter().chain(self.preview.map(|p| p.0));
        made.for_each(MadeFile::hand_over);
        Ok(())
    }
}

pub(crate) fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A picture pasted, `bytes` of a `extension`: written to a file of the app's own first, then
/// looked at as any file is (blocking).
pub(crate) fn look_at_pasted(
    bytes: Vec<u8>,
    extension: &str,
    filename: String,
    making: Option<&Making>,
) -> Result<Ready, LeftOut> {
    let failed = || LeftOut::Refused(words::PASTE_FAILED.to_owned());
    let making = making.ok_or_else(failed)?;
    let file = making.write(MadeFor::Pasted, extension, &bytes);
    let file = file.map_err(|_| failed())?;
    drop(bytes);
    let ready = look(file.path(), filename, Some(making))?;
    Ok(Ready {
        pasted: Some(file),
        ..ready
    })
}

/// The file at `path`, called `filename` in the message, with its preview made by `making`
/// (blocking). Its bytes are read only for a picture's preview, and never past the server's
/// size.
pub(crate) fn look(
    path: &Path,
    filename: String,
    making: Option<&Making>,
) -> Result<Ready, LeftOut> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Err(LeftOut::Unreadable(filename));
    };
    if meta.is_dir() {
        return Err(LeftOut::Folder);
    }
    if !meta.is_file() {
        // A pipe or a device: reading it might never end.
        return Err(LeftOut::Unreadable(filename));
    }
    if meta.len() > SIZE_MAX {
        return Err(LeftOut::Refused(TOO_LARGE.to_owned()));
    }
    // Asked now rather than when it uploads: one that can't be opened never shows as going.
    if std::fs::File::open(path).is_err() {
        return Err(LeftOut::Unreadable(filename));
    }
    Ok(Ready {
        source: path.to_string_lossy().into_owned(),
        filename,
        size_bytes: meta.len(),
        preview: making.and_then(|making| preview_of(path, making)),
        pasted: None,
    })
}

/// The preview of the picture at `path`, made by `making` (blocking); `None` for a file the kit
/// can't make one of.
fn preview_of(path: &Path, making: &Making) -> Option<(MadeFile, PreviewDraft)> {
    if !thumbnail::can_preview(path) {
        return None;
    }
    let made = thumbnail::make_preview(path).ok()?;
    let file = making.write(MadeFor::Preview, made.extension, &made.bytes);
    let draft = PreviewDraft {
        size_bytes: u64::try_from(made.bytes.len()).ok()?,
        // An image's header carries its size: the server reads it there.
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: made.blurhash,
    };
    Some((file.ok()?, draft))
}

/// A file given that is being looked at (and its preview made).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub n: u64,
    pub channel: ChannelId,
    pub name: String,
    /// Named like a picture (its tile shows `photo`).
    pub image: bool,
}

/// The files being looked at, in the order given.
#[derive(Debug, Default)]
pub(crate) struct Preparing {
    pub list: Vec<Waiting>,
    next: u64,
}

impl Preparing {
    /// Adds the file `name` (given in `channel`); its number.
    pub(crate) fn add(&mut self, channel: ChannelId, name: String) -> u64 {
        self.next += 1;
        let image = thumbnail::named_like_picture(&name);
        self.list.push(Waiting {
            n: self.next,
            channel,
            name,
            image,
        });
        self.next
    }

    /// Takes `n` off the list; whether it was on it (not removed meanwhile).
    pub(crate) fn take(&mut self, n: u64) -> bool {
        let had = self.list.len();
        self.list.retain(|w| w.n != n);
        self.list.len() != had
    }

    /// The files of `channel`'s composer still being prepared.
    pub(crate) fn in_channel(&self, channel: ChannelId) -> impl Iterator<Item = &Waiting> {
        self.list.iter().filter(move |w| w.channel == channel)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use kizuna_session::MadeFiles;

    use super::*;

    /// A 40 × 30 PNG of one colour.
    const PNG: [u8; 100] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 40, 0, 0, 0, 30, 8,
        2, 0, 0, 0, 209, 191, 203, 138, 0, 0, 0, 43, 73, 68, 65, 84, 120, 218, 237, 205, 49, 13, 0,
        0, 8, 3, 176, 201, 65, 14, 178, 145, 133, 12, 56, 154, 244, 111, 166, 235, 68, 196, 98,
        177, 88, 44, 22, 139, 197, 98, 177, 88, 252, 55, 94, 47, 158, 220, 76, 67, 108, 107, 58, 0,
        0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("kizuna-composer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_picture_goes_with_a_preview_made_here_and_other_files_without() {
        let folder = folder("look");
        let (picture, notes) = (folder.join("photo.png"), folder.join("notes.txt"));
        std::fs::write(&picture, PNG).unwrap();
        std::fs::write(&notes, b"not a picture").unwrap();
        let previews = folder.join("previews");
        let making = MadeFiles::new(previews.clone()).making();
        let seen = |path: &Path| look(path, name_of(path), Some(&making));
        let ready = seen(&picture).expect("a file");
        assert_eq!(
            (ready.filename.as_str(), ready.size_bytes),
            ("photo.png", 100)
        );
        let (made, draft) = ready.preview.as_ref().expect("a preview");
        assert!(draft.check().is_ok(), "within the contract's rules");
        assert!(!draft.blurhash.is_empty());
        assert!(made.path().is_file());
        assert!(seen(&notes).expect("a file").preview.is_none());
        // Never taken by the engine: its preview goes with it.
        drop(ready);
        let left = std::fs::read_dir(&previews).unwrap().count();
        assert_eq!((left, picture.is_file()), (0, true));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_folder_a_file_gone_and_one_too_large_are_left_out_unread() {
        let folder = folder("left-out");
        let previews = folder.join("previews");
        let making = MadeFiles::new(previews.clone()).making();
        assert_eq!(
            look(&folder, "design".into(), Some(&making)).err(),
            Some(LeftOut::Folder)
        );
        assert_eq!(
            look(&folder.join("gone.png"), "gone.png".into(), Some(&making)).err(),
            Some(LeftOut::Unreadable("gone.png".into()))
        );
        // 2 GB on paper (sparse): named like a picture, and nothing of it is read or made.
        let film = folder.join("film.png");
        let file = std::fs::File::create(&film).unwrap();
        file.set_len(2 * 1024 * 1024 * 1024).unwrap();
        assert_eq!(
            look(&film, "film.png".into(), Some(&making)).err(),
            Some(LeftOut::Refused(TOO_LARGE.to_owned()))
        );
        assert!(!previews.exists(), "no preview was begun");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn each_reason_is_said_once() {
        let gone = |name: &str| LeftOut::Unreadable(name.into());
        assert_eq!(said(&[]), None);
        assert_eq!(
            said(&[gone("a.png")]).as_deref(),
            Some("Couldn't read a.png.")
        );
        let many = [
            LeftOut::Folder,
            gone("a.png"),
            LeftOut::Folder,
            gone("b.png"),
            LeftOut::NoRoom,
        ];
        assert_eq!(
            said(&many).as_deref(),
            Some(
                "Folders can't be attached. Attach the files inside. \
                 Up to 10 files per message. Couldn't read 2 files."
            )
        );
    }

    #[test]
    fn files_given_wait_in_order_and_one_removed_never_begins() {
        let general = ChannelId::from_u128(1);
        let mut preparing = Preparing::default();
        let a = preparing.add(general, "a.png".into());
        let b = preparing.add(general, "b.pdf".into());
        let other = preparing.add(ChannelId::from_u128(2), "c.txt".into());
        let names: Vec<_> = preparing
            .in_channel(general)
            .map(|w| w.name.as_str())
            .collect();
        assert_eq!(names, ["a.png", "b.pdf"]);
        assert!(
            preparing.list.first().is_some_and(|w| w.image),
            "named like a picture"
        );
        assert!(preparing.take(b), "removed while it was prepared");
        assert!(!preparing.take(b), "so it never begins");
        assert!(preparing.take(a) && preparing.take(other));
        assert!(preparing.list.is_empty());
    }
}
