//! What goes on and comes off the system clipboard. The view reads the
//! clipboard (through arboard in the app, a fake in tests) into a [`Clip`];
//! this module decides what it means.
//!
//! Paste order, as in Notion and Slack: HTML when there is any (browsers,
//! Google Docs, Word, Notion, other Kizuna windows), else markdown-looking
//! text (editors, GitHub, terminals), else plain text. "Paste as plain text"
//! (⌘⇧V) takes only the text.

use crate::editor::Editor;
use crate::fragment::Fragment;
use crate::{html, markdown, safe_url};

/// Clipboard contents in the formats Kizuna reads and writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clip {
    pub html: Option<String>,
    pub text: Option<String>,
}

impl Clip {
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            html: None,
            text: Some(text.into()),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.html.as_deref().is_none_or(str::is_empty)
            && self.text.as_deref().is_none_or(str::is_empty)
    }
}

/// Reads a clip into rich text. `plain` ignores formatting.
#[must_use]
pub fn read(clip: &Clip, plain: bool) -> Fragment {
    let text = clip.text.as_deref().unwrap_or_default();
    if plain {
        return Fragment::from_plain(text);
    }
    if let Some(h) = clip.html.as_deref() {
        let f = html::import(h);
        if !f.is_empty() {
            return f;
        }
    }
    if markdown::looks_like_markdown(text) {
        return markdown::import(text);
    }
    Fragment::from_plain(text)
}

/// What copy puts on the clipboard: HTML for rich targets, plain text for
/// everything else.
#[must_use]
pub fn write(fragment: &Fragment) -> Clip {
    Clip {
        html: Some(html::export(fragment)),
        text: Some(fragment.plain_text()),
    }
}

/// A single safe URL and nothing else, as pasted from an address bar.
fn lone_url(clip: &Clip) -> Option<String> {
    let text = clip.text.as_deref()?.trim();
    if text.contains(char::is_whitespace) {
        return None;
    }
    safe_url(text)
}

impl Editor {
    /// Pastes clipboard contents. A lone URL pasted over selected text links
    /// that text instead of replacing it.
    pub fn paste_clip(&mut self, clip: &Clip, plain: bool) {
        if self.config().rich
            && !self.selection().is_empty()
            && let Some(url) = lone_url(clip)
        {
            self.set_link(Some(&url));
            return;
        }
        self.paste(&read(clip, plain));
    }

    /// The selection for the clipboard, or `None` when nothing is selected.
    #[must_use]
    pub fn copy_clip(&self) -> Option<Clip> {
        if self.selection().is_empty() {
            return None;
        }
        Some(write(&self.selected_fragment()))
    }

    /// Cut to a clip, or `None` when nothing is selected.
    pub fn cut_clip(&mut self) -> Option<Clip> {
        if self.selection().is_empty() {
            return None;
        }
        Some(write(&self.cut()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Config;

    fn rich() -> Editor {
        Editor::new(Config::RICH)
    }

    #[test]
    fn html_wins_then_markdown_then_plain_text() {
        let both = Clip {
            html: Some("<b>bold</b>".into()),
            text: Some("bold".into()),
        };
        assert_eq!(debug(&both, false), "**bold**\n");
        assert_eq!(debug(&both, true), "bold\n");
        assert_eq!(debug(&Clip::text("- a\n- b"), false), "- a\n- b\n");
        assert_eq!(debug(&Clip::text("- a\n- b"), true), "- a\n- b\n");
        assert_eq!(debug(&Clip::text("2 * 3 = 6"), false), "2 * 3 = 6\n");
        // HTML with nothing in it (an image copy) falls back to the text.
        let empty_html = Clip {
            html: Some("<img src=x>".into()),
            text: Some("caption".into()),
        };
        assert_eq!(debug(&empty_html, false), "caption\n");
    }

    fn debug(clip: &Clip, plain: bool) -> String {
        let mut e = rich();
        e.paste_clip(clip, plain);
        e.debug_text()
    }

    #[test]
    fn a_url_pasted_over_text_links_it() {
        let mut e = rich();
        e.insert_text("see docs");
        e.select(4, 8);
        e.paste_clip(&Clip::text("https://kizuna.app"), false);
        assert_eq!(e.plain_text(), "see docs");
        let f = e.to_fragment();
        assert!(matches!(
            &f.lines[0].inlines[1],
            crate::Inline::Text { text, marks } if text == "docs"
                && marks.link.as_deref() == Some("https://kizuna.app")
        ));
        // Not a URL: replaces as usual.
        e.select(4, 8);
        e.paste_clip(&Clip::text("javascript:alert(1)"), false);
        assert_eq!(e.plain_text(), "see javascript:alert(1)");
    }

    #[test]
    fn copy_writes_html_and_text_that_paste_back_the_same() {
        let mut e = rich();
        assert!(e.copy_clip().is_none());
        for c in "- **a** b".chars() {
            e.insert_text(&c.to_string());
        }
        e.select_all();
        let clip = e.copy_clip().expect("selection");
        assert_eq!(clip.text.as_deref(), Some("a b"));
        let mut other = rich();
        other.paste_clip(&clip, false);
        assert_eq!(other.debug_text(), e.debug_text());
        let cut = e.cut_clip().expect("selection");
        assert_eq!(cut, clip);
        assert_eq!(e.plain_text(), "");
    }
}
