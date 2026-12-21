//! A message's words (docs/04 §9.3 "Rich text", §9.6 "Message row"): the same rendering as
//! the composer, in `body` (`body-compact` in compact density), `text-primary`.
//!
//! | Part | Drawn |
//! |---|---|
//! | Bold, italic | the text face's bold; its italic |
//! | Strikethrough | a `line-text` line through the text, in its colour |
//! | Inline code | the code face, `code-inline-text` on `code-inline-bg` |
//! | Link | `accent-text`, always underlined; a click, or Enter while it has keyboard focus, opens the browser (http, https and mailto are all a body carries) |
//! | Mention | `mention-pill-text` on `mention-pill-bg`, at the role's mention weight |
//! | Spoiler | hidden on a `bg-pressed` fill (the author reads it) |
//! | List item | its marker in `text-secondary` in a `space-6` gutter per level (• ◦ ▪, or its number, tabular) |
//! | Quote | a `line-quote` bar in `border-strong`, its text inset `space-3-5`, in `text-secondary` |
//! | Code block | [`super::code_block`] |
//! | Only emoji | jumbo: each at `size-emoji-jumbo`, `space-1` apart, wrapping (§8.8.2) |
//!
//! A line is one shaped text with styled runs (the composer's styling), so a mention is a
//! tinted range of the line, not a separate pill element, and wraps with it. Its text, runs and
//! links are put together once ([`BodyLine::new`], when the message changes), not each frame.
//!
//! **Links and the keyboard.** A link inside a line can't hold focus itself (the line is one
//! shaped text), so each has a Tab stop of its own beside the text, named as the link and
//! pressed with Enter; while one holds keyboard focus, `ring-focus` is drawn round its words
//! (from the shaped text's layout, `space-1` clear of them each side, one box per line it
//! wraps onto), so the focus shows where the link is.

use std::ops::Range;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, Font, FontStyle, Hsla, InteractiveElement as _,
    InteractiveText, IntoElement, ParentElement as _, RenderOnce, SharedString, StrikethroughStyle,
    Styled as _, StyledText, TextRun, UnderlineStyle, Window, div,
};

use super::jumbo::jumbo;
use super::link::{link_ring, link_stop};
use super::{code_block, keyed_focus};
use crate::emoji::Playback;
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// How a run of text looks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Hidden until revealed (the author reads it).
    pub spoiler: bool,
    /// A mention's words ("@Mei Chen", "#design"): the pill's colours.
    pub mention: bool,
    /// Where a click goes (http, https or mailto).
    pub link: Option<SharedString>,
}

/// A run of text and how it looks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Run {
    pub text: SharedString,
    pub marks: Marks,
}

/// A link in a line: where its words are, where it goes, and its words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LineLink {
    range: Range<usize>,
    url: SharedString,
    words: SharedString,
}

/// A line of runs, put together once: its whole text, each run's length and marks, and its
/// links. Cloning shares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BodyLine {
    text: SharedString,
    runs: Arc<[(usize, Marks)]>,
    links: Arc<[LineLink]>,
    /// One run with no marks: drawn as a plain string, no runs or fonts made.
    plain: bool,
}

impl BodyLine {
    /// The line of `runs` (empty runs left out; none: a blank line).
    #[must_use]
    pub fn new(runs: &[Run]) -> Self {
        let mut text = String::new();
        let mut parts = Vec::with_capacity(runs.len());
        let mut links: Vec<LineLink> = Vec::new();
        for r in runs.iter().filter(|r| !r.text.is_empty()) {
            let start = text.len();
            text.push_str(&r.text);
            parts.push((r.text.len(), r.marks.clone()));
            if let Some(url) = &r.marks.link {
                // A link split over runs (part of it bold) is one link.
                match links.last_mut() {
                    Some(last) if last.url == *url && last.range.end == start => {
                        last.range.end = text.len();
                    }
                    _ => links.push(LineLink {
                        range: start..text.len(),
                        url: url.clone(),
                        words: SharedString::default(),
                    }),
                }
            }
        }
        for link in &mut links {
            link.words = SharedString::from(text[link.range.clone()].to_owned());
        }
        let plain = matches!(parts.as_slice(), [(_, marks)] if *marks == Marks::default());
        Self {
            plain,
            text: text.into(),
            runs: parts.into(),
            links: links.into(),
        }
    }

    /// Its whole text.
    #[must_use]
    pub const fn text(&self) -> &SharedString {
        &self.text
    }
}

/// What starts a list item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemMarker {
    Bullet,
    Number(u32),
}

impl ItemMarker {
    /// What it shows at `level` ("•", "◦", "▪", or "3.").
    #[must_use]
    pub fn label(self, level: u8) -> SharedString {
        match self {
            Self::Number(n) => format!("{n}.").into(),
            Self::Bullet => SharedString::new_static(match level {
                0 => "•",
                1 => "◦",
                _ => "▪",
            }),
        }
    }
}

/// One block of a body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BodyBlock {
    /// A line (blank when it has no text).
    Line(BodyLine),
    /// A list item `level` deep (0 to 2), its marker shown as `label` ([`ItemMarker::label`]).
    Item {
        marker: ItemMarker,
        label: SharedString,
        level: u8,
        line: BodyLine,
    },
    /// Quote lines, one bar beside them all.
    Quote(Arc<[BodyLine]>),
    /// A code block (`lang` may be empty).
    Code {
        lang: SharedString,
        text: SharedString,
    },
}

impl BodyBlock {
    /// A line of `runs`.
    #[must_use]
    pub fn line(runs: &[Run]) -> Self {
        Self::Line(BodyLine::new(runs))
    }

    /// A list item of `runs`, `level` deep.
    #[must_use]
    pub fn item(marker: ItemMarker, level: u8, runs: &[Run]) -> Self {
        Self::Item {
            marker,
            label: marker.label(level),
            level,
            line: BodyLine::new(runs),
        }
    }
}

/// A message's words. Build it with [`message_body`].
#[derive(IntoElement)]
pub struct MessageBody {
    id: ElementId,
    blocks: Arc<[BodyBlock]>,
    jumbo: Arc<[SharedString]>,
    /// Each jumbo emoji's playback (the caller's, keyed by message and emoji), so they can play.
    playing: Option<Arc<[Playback]>>,
    own: bool,
}

/// `blocks` (shared: put together once per message), with element `id`.
#[must_use]
pub fn message_body(id: impl Into<ElementId>, blocks: impl Into<Arc<[BodyBlock]>>) -> MessageBody {
    MessageBody {
        id: id.into(),
        blocks: blocks.into(),
        jumbo: Arc::from([]),
        playing: None,
        own: false,
    }
}

impl MessageBody {
    /// The body is only these emoji (1 to 10): drawn jumbo when the kit knows every one,
    /// otherwise as its blocks.
    #[must_use]
    pub fn only_emoji(mut self, emoji: impl Into<Arc<[SharedString]>>) -> Self {
        self.jumbo = emoji.into();
        self
    }

    /// The jumbo emoji can play (§8.8.3: once as the message arrives live or you send it, in
    /// a loop while the pointer rests on one): each on its playback in `playing`, in order, in
    /// a leaf view of its own. Without it they are stills.
    #[must_use]
    pub fn playing(mut self, playing: impl Into<Arc<[Playback]>>) -> Self {
        self.playing = Some(playing.into());
        self
    }

    /// Written by the reader: their own spoilers show.
    #[must_use]
    pub const fn own(mut self, own: bool) -> Self {
        self.own = own;
        self
    }
}

/// A font from a role.
fn font(style: &TypeStyle) -> Font {
    Font {
        family: style.family.clone(),
        features: style.features.clone(),
        fallbacks: style.fallbacks.clone(),
        weight: style.weight,
        style: FontStyle::Normal,
    }
}

/// The run for `len` bytes that look like `marks`, on text in `ink` (the composer's styling,
/// `text_editor/sources.rs`).
fn run(len: usize, marks: &Marks, ink: Hsla, own: bool, theme: &Theme) -> TextRun {
    let c = &theme.colors;
    let text = theme.message_text();
    let mut font = if marks.code {
        font(&theme.text.code)
    } else {
        font(text)
    };
    let mut color = ink;
    let mut background = None;
    let mut underline = None;
    let line = |color| UnderlineStyle {
        color: Some(color),
        thickness: theme.line.text,
        wavy: false,
    };
    if marks.code {
        color = c.code_inline_text;
        background = Some(c.code_inline_bg);
    }
    if marks.link.is_some() {
        color = c.accent_text;
        underline = Some(line(color));
    }
    if marks.mention {
        font.weight = theme.message_mention().weight;
        color = c.mention_pill_text;
        background = Some(c.mention_pill_bg);
    } else if marks.bold && !marks.code {
        // The code face is never bold (docs/04 §3.2).
        font.weight = theme.text.body_strong.weight;
    }
    if marks.italic && !marks.code {
        font.style = FontStyle::Italic;
        if !marks.bold
            && !marks.mention
            && let Some(weight) = text.italic_weight
        {
            font.weight = weight;
        }
    }
    if marks.spoiler {
        background = Some(c.bg_pressed);
        if !own {
            // Hidden: the words in the fill's own colour, no line.
            color = c.bg_pressed;
            underline = None;
        }
    }
    TextRun {
        len,
        font,
        color,
        background_color: background,
        underline,
        strikethrough: marks.strike.then_some(StrikethroughStyle {
            color: Some(color),
            thickness: theme.line.text,
        }),
    }
}

/// A line in `ink`, as one shaped text with element `id`; `path` names where its links' Tab
/// stops are kept. Links open the browser.
fn line(
    id: ElementId,
    path: &[ElementId],
    body: &BodyLine,
    ink: Hsla,
    own: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if body.plain {
        // Most lines: the body's own style in `ink`, a plain string.
        return div()
            .min_w_0()
            .text_color(ink)
            .child(body.text.clone())
            .into_any_element();
    }
    let theme = std::sync::Arc::clone(cx.theme());
    if body.text.is_empty() {
        // A blank line keeps its height.
        return div().h(theme.message_text().line_height).into_any_element();
    }
    let stops: Vec<FocusHandle> = (0..body.links.len())
        .map(|i| {
            let key = ElementId::NamedInteger(SharedString::new_static("link"), i as u64);
            keyed_focus(path, key, window, cx)
        })
        .collect();
    // The ring shows as every ring does (`focus::rings_shown`).
    let focused = stops
        .iter()
        .position(|f| f.is_focused(window))
        .filter(|_| crate::focus::rings_shown(window, cx));
    let focused = focused.map(|i| body.links[i].range.clone());
    let runs: Vec<TextRun> = body
        .runs
        .iter()
        .map(|(len, marks)| run(*len, marks, ink, own, &theme))
        .collect();
    let styled = StyledText::new(body.text.clone()).with_runs(runs);
    let ring = focused.map(|range| link_ring(styled.layout().clone(), range, &theme));
    if body.links.is_empty() {
        // Nothing to reach: a plain element (most lines), no state of its own.
        return div().min_w_0().child(styled).into_any_element();
    }
    let el = div().id(id).relative().min_w_0();
    let ranges: Vec<Range<usize>> = body.links.iter().map(|l| l.range.clone()).collect();
    let links = Arc::clone(&body.links);
    let targets: Vec<AnyElement> = body
        .links
        .iter()
        .zip(&stops)
        .enumerate()
        .map(|(i, (link, focus))| {
            let url = link.url.clone();
            let open = move |_: &mut Window, cx: &mut App| cx.open_url(&url);
            link_stop(i, link.words.clone(), focus, open, window, cx)
        })
        .collect();
    el.child(
        InteractiveText::new("text", styled).on_click(ranges, move |ix, _, cx| {
            if let Some(link) = links.get(ix) {
                cx.open_url(&link.url);
            }
        }),
    )
    .children(targets)
    .children(ring)
    .into_any_element()
}

impl RenderOnce for MessageBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.jumbo.is_empty() {
            let playing = self.playing.as_deref();
            if let Some(jumbo) = window.with_id(self.id.clone(), |window| {
                jumbo(&self.jumbo, playing, window, cx)
            }) {
                return jumbo;
            }
        }
        let theme = std::sync::Arc::clone(cx.theme());
        let c = &theme.colors;
        let own = self.own;
        let mut blocks: Vec<AnyElement> = Vec::with_capacity(self.blocks.len());
        for (i, block) in self.blocks.iter().enumerate() {
            let at = ElementId::Integer(i as u64);
            let path = [self.id.clone(), at.clone()];
            blocks.push(match block {
                BodyBlock::Line(body) => line(at, &path, body, c.text_primary, own, window, cx),
                BodyBlock::Item {
                    marker: m,
                    label,
                    level,
                    line: body,
                } => div()
                    .id(at)
                    .flex()
                    .pl(theme.space.s6 * f32::from(*level))
                    .child(
                        div()
                            .flex_none()
                            .w(theme.space.s6)
                            .text_color(c.text_secondary)
                            .when(matches!(m, ItemMarker::Number(_)), |d| {
                                d.type_style(&theme.message_text().tabular())
                            })
                            .child(label.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(line(
                        "line".into(),
                        &path,
                        body,
                        c.text_primary,
                        own,
                        window,
                        cx,
                    )))
                    .into_any_element(),
                BodyBlock::Quote(lines) => {
                    let mut column = Vec::with_capacity(lines.len());
                    for (j, body) in lines.iter().enumerate() {
                        let id = ElementId::Integer(j as u64);
                        let path = [self.id.clone(), at.clone(), id.clone()];
                        column.push(line(id, &path, body, c.text_secondary, own, window, cx));
                    }
                    div()
                        .id(at)
                        .flex()
                        .child(div().flex_none().w(theme.line.quote).bg(c.border_strong))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pl(theme.space.s3_5)
                                .flex()
                                .flex_col()
                                .children(column),
                        )
                        .into_any_element()
                }
                BodyBlock::Code { lang, text } => {
                    code_block(at, lang.clone(), text.clone()).into_any_element()
                }
            });
        }
        div()
            .id(self.id)
            .min_w_0()
            .flex()
            .flex_col()
            .type_style(theme.message_text())
            .text_color(c.text_primary)
            .children(blocks)
            .into_any_element()
    }
}
