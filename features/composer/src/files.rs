//! Files and emoji from the tool row: `paperclip` picks files (each begins uploading at once,
//! a tile in the tray), a tile's `x` removes it and its Try again begins it again; `smile`
//! opens the emoji picker over the frame, and a pick goes in at the caret.

use std::path::Path;

use gpui::{Context, PathPromptOptions, Window};
use kizuna_client_engine::MediaIntent;
use kizuna_client_store::UploadId;
use kizuna_session::{ChannelId, Intent, Outcome};
use kizuna_ui_kit::emoji::{EmojiPicker, Opener, PickerEvent};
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
            let _ = view.update(cx, |view, cx| view.attach(channel, &paths, cx));
        })
        .detach();
    }

    /// Begins uploading `paths` in `channel`'s composer.
    pub(crate) fn attach(
        &mut self,
        channel: ChannelId,
        paths: &[std::path::PathBuf],
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            let Some((source, filename, size_bytes)) = file_at(path) else {
                continue;
            };
            let attach = MediaIntent::AttachFile {
                channel,
                source,
                filename,
                size_bytes,
                preview: None,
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
