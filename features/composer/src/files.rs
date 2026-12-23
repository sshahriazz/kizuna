//! Files in the tray: picked with `paperclip`, dropped on the pane or pasted (G41). Each shows
//! its tile at once ("Preparing…") and begins uploading as it is ready, in the order given; a
//! tile's `x` removes it and its Try again begins it again.
//!
//! **What is read, and when.** Nothing on the UI thread. One file at a time, off it: its size
//! and kind first (a folder, a file gone or past the server's size is left out and said), then,
//! for a picture, its preview (slice 11.2): a small JPEG or PNG and its BlurHash, uploaded
//! beside it, so people see it at once and the server never decodes anything. So 50 files
//! dropped at once hold one decoded picture in memory, and a 2 GB file none of its bytes; the
//! upload streams each file from disk as it goes, and one that vanished by then fails in its
//! tile. A picture pasted from the clipboard has no file: its bytes are written to one first
//! ([`ComposerView::paste`]), beside the previews in the app's own cache folder
//! (`kizuna_session::previews_folder`), the person's alone.
//!
//! **How many.** Up to ten on a message (the contract's), counting those in the tray: the first
//! ones go in, the rest are left out and said.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use gpui::{Context, PathPromptOptions, SharedString};
use kizuna_client_core::backend::media::limits::{ATTACHMENTS_MAX, SIZE_MAX, TOO_LARGE};
use kizuna_client_engine::{MadePreview, MediaIntent};
use kizuna_client_store::UploadId;
use kizuna_client_view::composer::words;
use kizuna_session::{ChannelId, Intent, Outcome, PreviewDraft};
use kizuna_ui_kit::composer::Dropping;
use kizuna_ui_kit::media::thumbnail;
use kizuna_ui_kit::text_editor::PastedFiles;

use crate::view::ComposerView;

/// Why a file given doesn't go in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LeftOut {
    Folder,
    /// Gone, or not this person's to read: its name.
    Unreadable(String),
    /// The contract's rule it breaks.
    Refused(String),
    /// No room for it in the message.
    NoRoom,
}

/// What is said about the files left out, each reason once: `None` when all went in.
fn said(left_out: &[LeftOut]) -> Option<String> {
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

/// A file as the engine takes it: where it is, its name, its size and its preview.
#[derive(Debug)]
struct Ready {
    source: String,
    filename: String,
    size_bytes: u64,
    preview: Option<MadePreview>,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The file at `path`, called `filename` in the message, with its preview made in `folder`
/// (blocking). Its bytes are read only for a picture's preview, and never past the server's
/// size.
fn look(path: &Path, filename: String, folder: Option<&Path>) -> Result<Ready, LeftOut> {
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
        preview: folder.and_then(|folder| preview_in(path, folder)),
    })
}

/// The preview of the picture at `path`, made in `folder` (blocking); `None` for a file the kit
/// can't make one of.
fn preview_in(path: &Path, folder: &Path) -> Option<MadePreview> {
    if !thumbnail::can_preview(path) {
        return None;
    }
    let made = thumbnail::make_preview(path, folder).ok()?;
    Some(MadePreview {
        source: made.path.to_string_lossy().into_owned(),
        draft: PreviewDraft {
            size_bytes: made.size_bytes,
            // An image's header carries its size: the server reads it there.
            width: 0,
            height: 0,
            duration_ms: 0,
            blurhash: made.blurhash,
        },
    })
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
    fn add(&mut self, channel: ChannelId, name: String) -> u64 {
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
    fn take(&mut self, n: u64) -> bool {
        let had = self.list.len();
        self.list.retain(|w| w.n != n);
        self.list.len() != had
    }

    /// The files of `channel`'s composer still being prepared.
    pub(crate) fn in_channel(&self, channel: ChannelId) -> impl Iterator<Item = &Waiting> {
        self.list.iter().filter(move |w| w.channel == channel)
    }
}

impl ComposerView {
    /// `paperclip`: the system's file picker; each file picked begins uploading.
    pub(crate) fn pick_files(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let _ = view.update(cx, |view, cx| view.attach(channel, paths, cx));
        })
        .detach();
    }

    /// What dropping files on its pane does now: they are attached ("Drop to attach to
    /// #design"), or refused with why (you may not post there). `None` with no channel open.
    #[must_use]
    pub fn dropping(&self) -> Option<Dropping> {
        let model = self.model()?;
        Some(match &model.read_only {
            Some(why) => Dropping::Refuses(SharedString::from(why.clone())),
            None => Dropping::Takes(words::drop_to_attach(&model.placeholder).into()),
        })
    }

    /// Files dropped on its pane, by where they are: attached in the open channel.
    pub fn drop_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let may = self.model().is_some_and(|m| m.read_only.is_none());
        if let Some(channel) = self.channel().filter(|_| may) {
            self.attach(channel, paths, cx);
        }
    }

    /// Files pasted in the field, or a picture: its bytes are written to a file of the app's
    /// own first, off the UI thread, and it goes as any file does.
    pub(crate) fn paste(&mut self, pasted: PastedFiles, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let (format, bytes) = match pasted {
            PastedFiles::Paths(paths) => {
                self.attach(channel, paths, cx);
                return;
            }
            PastedFiles::Picture { format, bytes } => (format, bytes),
        };
        if self.room(channel, cx) == 0 {
            self.left_out(channel, &[LeftOut::NoRoom], cx);
            return;
        }
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > SIZE_MAX {
            self.left_out(channel, &[LeftOut::Refused(TOO_LARGE.to_owned())], cx);
            return;
        }
        let extension = format.extension();
        let filename = words::pasted(extension);
        let n = self.preparing.add(channel, filename.clone());
        cx.notify();
        let folder = self.previews.clone();
        cx.spawn(async move |view, cx| {
            let looked = cx
                .background_executor()
                .spawn(async move {
                    let failed = || LeftOut::Refused(words::PASTE_FAILED.to_owned());
                    let folder = folder.ok_or_else(failed)?;
                    let path =
                        thumbnail::keep_pasted(&bytes, extension, &folder).map_err(|_| failed())?;
                    drop(bytes);
                    look(&path, filename, Some(&folder))
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                if let Err(why) = view.prepared(channel, n, looked, cx) {
                    view.left_out(channel, &[why], cx);
                }
            });
        })
        .detach();
    }

    /// How many more files `channel`'s message takes.
    fn room(&self, channel: ChannelId, cx: &gpui::App) -> usize {
        let going = self.session.read(cx).uploads().in_channel(channel).count();
        let waiting = self.preparing.in_channel(channel).count();
        ATTACHMENTS_MAX.saturating_sub(going + waiting)
    }

    /// Shows a tile for each of `paths` there is room for in `channel`'s composer at once, then
    /// begins uploading each, in order, as it has been looked at off the UI thread. One left
    /// out (a folder, a file gone) leaves its place to the next.
    pub(crate) fn attach(
        &mut self,
        channel: ChannelId,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let mut rest = VecDeque::from(paths);
        let mut waiting: VecDeque<(u64, PathBuf)> = VecDeque::new();
        for _ in 0..self.room(channel, cx) {
            let Some(path) = rest.pop_front() else {
                break;
            };
            waiting.push_back((self.preparing.add(channel, name_of(&path)), path));
        }
        cx.notify();
        let folder = self.previews.clone();
        cx.spawn(async move |view, cx| {
            let mut left_out = Vec::new();
            while let Some((n, path)) = waiting.pop_front() {
                let folder = folder.clone();
                let looked = cx
                    .background_executor()
                    .spawn(async move { look(&path, name_of(&path), folder.as_deref()) })
                    .await;
                let went = view.update(cx, |view, cx| {
                    let Err(why) = view.prepared(channel, n, looked, cx) else {
                        return;
                    };
                    left_out.push(why);
                    if let Some(next) = rest.pop_front() {
                        waiting.push_back((view.preparing.add(channel, name_of(&next)), next));
                    }
                });
                if went.is_err() {
                    return;
                }
            }
            left_out.extend((!rest.is_empty()).then_some(LeftOut::NoRoom));
            let _ = view.update(cx, |view, cx| view.left_out(channel, &left_out, cx));
        })
        .detach();
    }

    /// File `n` has been looked at: it begins uploading, unless it was removed meanwhile.
    fn prepared(
        &mut self,
        channel: ChannelId,
        n: u64,
        looked: Result<Ready, LeftOut>,
        cx: &mut Context<Self>,
    ) -> Result<(), LeftOut> {
        cx.notify();
        if !self.preparing.take(n) {
            return Ok(());
        }
        let file = looked?;
        let attach = MediaIntent::AttachFile {
            channel,
            source: file.source,
            filename: file.filename,
            size_bytes: file.size_bytes,
            preview: file.preview,
        };
        match self.intent(Intent::Media(attach), cx) {
            Outcome::Refused(why) => Err(LeftOut::Refused(why.message().to_owned())),
            _ => Ok(()),
        }
    }

    /// Says which files didn't go in, and why: over the frame, or aloud if `channel` is no
    /// longer the one shown.
    fn left_out(&mut self, channel: ChannelId, files: &[LeftOut], cx: &mut Context<Self>) {
        let Some(said) = said(files) else {
            return;
        };
        if self.channel() == Some(channel) {
            self.refuse(said, cx);
        } else {
            self.session.update(cx, |s, cx| s.announce(said, false, cx));
        }
    }

    /// A preparing tile's `x`: the file never begins uploading.
    pub(crate) fn remove_preparing(&mut self, n: u64, cx: &mut Context<Self>) {
        if self.preparing.take(n) {
            cx.notify();
        }
    }

    /// A tile's `x`: the file goes (its upload cancelled).
    pub(crate) fn remove_file(&mut self, upload: UploadId, cx: &mut Context<Self>) {
        self.intent(Intent::Media(MediaIntent::RemoveUpload { upload }), cx);
    }

    /// A failed tile's Try again.
    pub(crate) fn retry_file(&mut self, upload: UploadId, cx: &mut Context<Self>) {
        self.intent(Intent::Media(MediaIntent::RetryUpload { upload }), cx);
    }
}

#[cfg(test)]
mod tests {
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
        let seen = |path: &Path| look(path, name_of(path), Some(&previews));
        let ready = seen(&picture).expect("a file");
        assert_eq!(
            (ready.filename.as_str(), ready.size_bytes),
            ("photo.png", 100)
        );
        let made = ready.preview.expect("a preview");
        assert!(made.draft.check().is_ok(), "within the contract's rules");
        assert!(!made.draft.blurhash.is_empty());
        assert!(Path::new(&made.source).is_file());
        assert!(seen(&notes).expect("a file").preview.is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_folder_a_file_gone_and_one_too_large_are_left_out_unread() {
        let folder = folder("left-out");
        let previews = folder.join("previews");
        assert_eq!(
            look(&folder, "design".into(), Some(&previews)).err(),
            Some(LeftOut::Folder)
        );
        assert_eq!(
            look(&folder.join("gone.png"), "gone.png".into(), Some(&previews)).err(),
            Some(LeftOut::Unreadable("gone.png".into()))
        );
        // 2 GB on paper (sparse): named like a picture, and nothing of it is read or made.
        let film = folder.join("film.png");
        let file = std::fs::File::create(&film).unwrap();
        file.set_len(2 * 1024 * 1024 * 1024).unwrap();
        assert_eq!(
            look(&film, "film.png".into(), Some(&previews)).err(),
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
