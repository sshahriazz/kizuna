//! The system clipboard as text editors see it: a [`Clip`] with HTML and plain text (ported
//! from v1, slice 1.4).
//!
//! GPUI's own clipboard carries text only (plus private metadata), so by default rich text
//! survives copy and paste between Kizuna fields (the HTML rides along as metadata) but
//! formatting copied in a browser or document is lost. The desktop app installs a backend that
//! reads and writes the platform's HTML flavour too ([`install`]).

use std::path::PathBuf;
use std::rc::Rc;

pub use gpui::ImageFormat;
use gpui::{App, ClipboardEntry, ClipboardItem, Global};
pub use kizuna_rich_text::Clip;

/// Reads and writes the clipboard.
pub trait Backend: 'static {
    fn read(&self, cx: &mut App) -> Clip;
    fn write(&self, clip: &Clip, cx: &mut App);
}

struct Installed(Rc<dyn Backend>);

impl Global for Installed {}

/// Uses `backend` for every editor from now on.
pub fn install(backend: impl Backend, cx: &mut App) {
    cx.set_global(Installed(Rc::new(backend)));
}

fn backend(cx: &App) -> Rc<dyn Backend> {
    cx.try_global::<Installed>()
        .map_or_else(|| Rc::new(Gpui) as Rc<dyn Backend>, |b| Rc::clone(&b.0))
}

/// What the clipboard holds now.
pub fn read(cx: &mut App) -> Clip {
    backend(cx).read(cx)
}

/// Files or a picture on the clipboard, for a field that takes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PastedFiles {
    /// Files copied in the system's file manager: where they are, not yet read.
    Paths(Vec<PathBuf>),
    /// A picture with no file of its own (a screenshot, "Copy image"): its bytes, in `format`.
    Picture { format: ImageFormat, bytes: Vec<u8> },
}

/// The files on the clipboard, or its picture when it holds no words (words copied with a
/// picture of them, from a spreadsheet or a document, paste as words). `None`: neither.
pub fn files(cx: &mut App) -> Option<PastedFiles> {
    let item = cx.read_from_clipboard()?;
    let entries = item.into_entries();
    let mut picture = None;
    let mut words = false;
    for entry in entries {
        match entry {
            ClipboardEntry::ExternalPaths(paths) if !paths.paths().is_empty() => {
                return Some(PastedFiles::Paths(paths.paths().to_vec()));
            }
            ClipboardEntry::ExternalPaths(_) => {}
            ClipboardEntry::String(text) => words |= !text.text().trim().is_empty(),
            ClipboardEntry::Image(image) => picture = Some(image),
        }
    }
    picture
        .filter(|image| !words && !image.bytes.is_empty())
        .map(|image| PastedFiles::Picture {
            format: image.format,
            bytes: image.bytes,
        })
}

/// Puts `clip` on the clipboard.
pub fn write(clip: &Clip, cx: &mut App) {
    backend(cx).write(clip, cx);
}

/// Marks Kizuna's HTML in GPUI clipboard metadata (other GPUI apps put their own metadata
/// there).
const HTML_TAG: &str = "kizuna-html:";

/// A GPUI clipboard item as a [`Clip`]: its text, and Kizuna's HTML if it carries it.
#[must_use]
pub fn clip_of(item: &ClipboardItem) -> Clip {
    Clip {
        html: item
            .metadata()
            .and_then(|m| m.strip_prefix(HTML_TAG))
            .map(str::to_owned),
        text: item.text(),
    }
}

/// GPUI's clipboard: text everywhere, HTML between Kizuna fields.
pub struct Gpui;

impl Backend for Gpui {
    fn read(&self, cx: &mut App) -> Clip {
        cx.read_from_clipboard()
            .map_or_else(Clip::default, |item| clip_of(&item))
    }

    fn write(&self, clip: &Clip, cx: &mut App) {
        let text = clip.text.clone().unwrap_or_default();
        let item = match &clip.html {
            Some(html) => {
                ClipboardItem::new_string_with_metadata(text, format!("{HTML_TAG}{html}"))
            }
            None => ClipboardItem::new_string(text),
        };
        cx.write_to_clipboard(item);
    }
}
