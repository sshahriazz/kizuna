//! Files and emoji from the tool row: `paperclip` picks files (each begins uploading at once,
//! a tile in the tray), a tile's `x` removes it and its Try again begins it again; `smile`
//! opens the emoji picker over the frame, and a pick goes in at the caret.
//!
//! A picture's preview is made on this device before it uploads (slice 11.2): a small JPEG or
//! PNG and its BlurHash, made off the UI thread ([`kizuna_ui_kit::media::thumbnail`]) and
//! uploaded beside it, so the people who see the message see it at once and the server never
//! decodes anything. A file the kit can't make one of goes without.

use std::path::Path;

use gpui::{Context, PathPromptOptions, Window};
use kizuna_client_engine::{MadePreview, MediaIntent};
use kizuna_client_store::UploadId;
use kizuna_session::{ChannelId, Intent, Outcome, PreviewDraft};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
use kizuna_ui_kit::media::thumbnail;
use kizuna_ui_kit::overlay::{Kind, Side};

use crate::view::ComposerView;

/// A file as the engine takes it: where it is, its name, its size; `None` if it can't be
/// read (gone, or a folder).
fn file_at(path: &Path) -> Option<(String, String, u64)> {
    let meta = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some((path.to_string_lossy().into_owned(), name, meta.len()))
}

/// A file picked: where it is, its name, its size and its preview.
type Picked = (String, String, u64, Option<MadePreview>);

/// The preview of the picture at `path`, made in the temporary folder's `kizuna-previews`
/// (blocking); `None` for a file the kit can't make one of.
fn preview_of(path: &Path) -> Option<MadePreview> {
    if !thumbnail::can_preview(path) {
        return None;
    }
    let folder = std::env::temp_dir().join("kizuna-previews");
    let made = thumbnail::make_preview(path, &folder).ok()?;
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

    /// Begins uploading `paths` in `channel`'s composer, in order, once their previews are
    /// made off the UI thread.
    pub(crate) fn attach(
        &mut self,
        channel: ChannelId,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let made = cx.background_executor().spawn(async move {
            paths
                .iter()
                .filter_map(|path| {
                    let (source, filename, size) = file_at(path)?;
                    Some((source, filename, size, preview_of(path)))
                })
                .collect::<Vec<Picked>>()
        });
        cx.spawn(async move |view, cx| {
            let picked = made.await;
            let _ = view.update(cx, |view, cx| view.attach_picked(channel, picked, cx));
        })
        .detach();
    }

    /// Begins uploading each of `picked` in `channel`'s composer.
    fn attach_picked(&mut self, channel: ChannelId, picked: Vec<Picked>, cx: &mut Context<Self>) {
        for (source, filename, size_bytes, preview) in picked {
            let attach = MediaIntent::AttachFile {
                channel,
                source,
                filename,
                size_bytes,
                preview,
            };
            if let Outcome::Refused(why) = self.intent(Intent::Media(attach), cx) {
                self.refused = Some(why.message().to_owned().into());
                cx.notify();
            }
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

    /// `smile`: the emoji picker over the frame; a pick goes in at the caret (Shift-Enter
    /// picks and keeps it open), and focus comes back to the field as it closes.
    pub(crate) fn pick_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.frame.get();
        let picker = self.slot.open(
            Kind::Popover,
            |view: &mut Self| &mut view.slot,
            move |window, cx| EmojiPicker::new(Opener::Composer, at, Side::Above, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe(&picker, |view, _, event: &PickerEvent, cx| {
            let PickerEvent::Picked { emoji, .. } = event;
            let emoji = emoji.clone();
            view.editor.update(cx, |editor, cx| {
                editor.update_editor(cx, |e| e.insert_text(&emoji));
            });
        });
        self.slot.keep(picked);
        cx.notify();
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

    #[test]
    fn a_picture_goes_with_a_preview_made_here_and_other_files_without() {
        let folder = std::env::temp_dir().join(format!("kizuna-composer-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (picture, notes) = (folder.join("photo.png"), folder.join("notes.txt"));
        std::fs::write(&picture, PNG).unwrap();
        std::fs::write(&notes, b"not a picture").unwrap();
        let made = preview_of(&picture).expect("a preview");
        assert!(made.draft.check().is_ok(), "within the contract's rules");
        assert!(!made.draft.blurhash.is_empty());
        assert!(Path::new(&made.source).is_file());
        assert_eq!(file_at(&picture).map(|f| f.2), Some(100));
        assert!(preview_of(&notes).is_none());
        assert!(file_at(&folder).is_none(), "a folder isn't a file");
        let _ = std::fs::remove_file(&made.source);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
