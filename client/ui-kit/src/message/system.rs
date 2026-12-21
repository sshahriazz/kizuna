//! A system message's line (docs/04 §9.6, row variants: joins, pins, renames, channel
//! events): the sentence in `small`, `text-secondary`, people's names in `text-primary`, then
//! `space-2` later the time in `caption`, `text-muted`, tabular. The event's icon sits in the
//! row's avatar column ([`super::Lead::Icon`]). A piece that points at a message ("a
//! message") is a link that jumps to it: pressed, or reached by Tab and pressed with Enter (its
//! Tab stop beside the sentence, as a body's links have, `ring-focus` round its words while it has
//! focus).
//!
//! The sentence is put together once ([`SystemText::new`]), not each frame.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, Font, FontStyle, Hsla, InteractiveElement as _, InteractiveText,
    IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, StyledText, TextRun,
    UnderlineStyle, Window, div,
};

use super::link::{link_ring, link_stop};
use super::{OnPress, keyed_focus};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A piece of a system message's sentence.
pub enum SystemPiece {
    /// A person's name, in `text-primary`.
    Name(SharedString),
    /// Words, in `text-secondary`.
    Text(SharedString),
    /// Words that jump to a message when pressed (underlined, `text-secondary`).
    Link(SharedString),
}

/// What a run of the sentence is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Tone {
    Name,
    Text,
    Link,
}

/// A system message's sentence, put together once: its text, its runs and its links' places
/// and words. Cloning shares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SystemText {
    text: SharedString,
    runs: Arc<[(usize, Tone)]>,
    links: Arc<[(Range<usize>, SharedString)]>,
}

impl SystemText {
    /// The sentence of `pieces` (empty ones left out).
    #[must_use]
    pub fn new(pieces: &[SystemPiece]) -> Self {
        let mut text = String::new();
        let mut runs = Vec::with_capacity(pieces.len());
        let mut links = Vec::new();
        for piece in pieces {
            let (words, tone) = match piece {
                SystemPiece::Name(w) => (w, Tone::Name),
                SystemPiece::Text(w) => (w, Tone::Text),
                SystemPiece::Link(w) => (w, Tone::Link),
            };
            if words.is_empty() {
                continue;
            }
            let start = text.len();
            text.push_str(words);
            runs.push((words.len(), tone));
            if tone == Tone::Link {
                links.push((start..text.len(), words.clone()));
            }
        }
        Self {
            text: text.into(),
            runs: runs.into(),
            links: links.into(),
        }
    }
}

/// A system message's line. Build it with [`system_line`].
#[derive(IntoElement)]
pub struct SystemLine {
    id: ElementId,
    text: SystemText,
    presses: Vec<OnPress>,
    time: SharedString,
}

/// The sentence `text`, at `time` ("09:14"), with element `id`; its links (in order) do
/// `presses`.
#[must_use]
pub fn system_line(
    id: impl Into<ElementId>,
    text: SystemText,
    presses: Vec<OnPress>,
    time: impl Into<SharedString>,
) -> SystemLine {
    SystemLine {
        id: id.into(),
        text,
        presses,
        time: time.into(),
    }
}

/// The run for `len` bytes in `small`, in `color`, underlined when it is a link.
fn run(len: usize, color: Hsla, link: bool, theme: &Theme) -> TextRun {
    let small = &theme.text.small;
    TextRun {
        len,
        font: Font {
            family: small.family.clone(),
            features: small.features.clone(),
            fallbacks: small.fallbacks.clone(),
            weight: small.weight,
            style: FontStyle::Normal,
        },
        color,
        background_color: None,
        underline: link.then_some(UnderlineStyle {
            color: Some(color),
            thickness: theme.line.text,
            wavy: false,
        }),
        strikethrough: None,
    }
}

impl RenderOnce for SystemLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let c = &theme.colors;
        let links = &self.text.links;
        let path = std::slice::from_ref(&self.id);
        let stops: Vec<_> = (0..links.len().min(self.presses.len()))
            .map(|i| {
                let key = ElementId::NamedInteger(SharedString::new_static("link"), i as u64);
                keyed_focus(path, key, window, cx)
            })
            .collect();
        let focused = stops
            .iter()
            .position(|f| f.is_focused(window))
            .filter(|_| crate::focus::rings_shown(window, cx))
            .map(|i| links[i].0.clone());
        let runs: Vec<TextRun> = self
            .text
            .runs
            .iter()
            .map(|(len, tone)| {
                let color = match tone {
                    Tone::Name => c.text_primary,
                    Tone::Text | Tone::Link => c.text_secondary,
                };
                run(*len, color, *tone == Tone::Link, &theme)
            })
            .collect();
        let styled = StyledText::new(self.text.text.clone()).with_runs(runs);
        let ring = focused.map(|range| link_ring(styled.layout().clone(), range, &theme));
        let sentence = div().id("sentence").relative().min_w_0();
        let sentence = if stops.is_empty() {
            sentence.child(styled)
        } else {
            let ranges: Vec<Range<usize>> = links.iter().map(|(r, _)| r.clone()).collect();
            let targets: Vec<AnyElement> = stops
                .iter()
                .zip(links.iter().zip(&self.presses))
                .enumerate()
                .map(|(i, (focus, ((_, words), press)))| {
                    let press = press.clone();
                    let on = move |window: &mut Window, cx: &mut App| press(window, cx);
                    link_stop(i, words.clone(), focus, on, window, cx)
                })
                .collect();
            let presses = self.presses;
            sentence
                .child(InteractiveText::new("text", styled).on_click(
                    ranges,
                    move |ix, window, cx| {
                        if let Some(press) = presses.get(ix) {
                            press(window, cx);
                        }
                    },
                ))
                .children(targets)
                .children(ring)
        };
        div()
            .id(self.id)
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(theme.space.s2)
            .type_style(&theme.text.small)
            .child(sentence)
            .child(
                div()
                    .flex_none()
                    .type_style(&theme.text.caption.tabular())
                    .text_color(c.text_muted)
                    .child(self.time),
            )
    }
}
