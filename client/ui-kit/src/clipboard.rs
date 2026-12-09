//! The system clipboard as text editors see it: a [`Clip`] with HTML and plain text (ported
//! from v1, slice 1.4).
//!
//! GPUI's own clipboard carries text only (plus private metadata), so by default rich text
//! survives copy and paste between Kizuna fields (the HTML rides along as metadata) but
//! formatting copied in a browser or document is lost. The desktop app installs a backend that
//! reads and writes the platform's HTML flavour too ([`install`]).

use std::rc::Rc;

use gpui::{App, ClipboardItem, Global};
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
