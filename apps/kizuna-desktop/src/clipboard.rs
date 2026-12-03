//! The system clipboard with HTML (slice 1.4): text copied in a browser,
//! Google Docs, Word or Notion pastes with its formatting, and text copied
//! from Kizuna pastes formatted into those apps. GPUI's clipboard carries
//! plain text only, so this backend uses arboard.

use gpui::App;
use kizuna_rich_text::Clip;
use kizuna_ui_kit::clipboard::{self, Backend, Gpui};

struct Arboard;

impl Backend for Arboard {
    fn read(&self, cx: &mut App) -> Clip {
        match arboard::Clipboard::new() {
            Ok(mut board) => {
                let html = board.get().html().ok().filter(|h| !h.trim().is_empty());
                let text = board.get_text().ok();
                Clip { html, text }
            }
            Err(err) => {
                log::warn!("clipboard unavailable, pasting text only: {err}");
                Gpui.read(cx)
            }
        }
    }

    fn write(&self, clip: &Clip, cx: &mut App) {
        let text = clip.text.clone().unwrap_or_default();
        let written = arboard::Clipboard::new().and_then(|mut board| match &clip.html {
            Some(html) => board.set().html(html.clone(), Some(text.clone())),
            None => board.set().text(text.clone()),
        });
        if let Err(err) = written {
            log::warn!("clipboard unavailable, copying text only: {err}");
            Gpui.write(clip, cx);
        }
    }
}

/// Makes every editor in the app use the system clipboard with HTML.
pub fn install(cx: &mut App) {
    clipboard::install(Arboard, cx);
}
