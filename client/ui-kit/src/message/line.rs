//! One line of a message's words, drawn (docs/04 §9.3 "Rich text"): one shaped text with
//! styled runs (the composer's styling, `text_editor/sources.rs`), its links and spoilers
//! pressed by the pointer on their words and by the keyboard on Tab stops of their own beside
//! the text (`link`, `spoiler`), each with `ring-focus` round its words while its stop holds
//! keyboard focus.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, Font, FontStyle, Hsla,
    InteractiveElement as _, InteractiveText, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, StrikethroughStyle, Styled as _, StyledText, TextRun,
    UnderlineStyle, Window, div,
};

use super::body::{BodyLine, Marks};
use super::link::{link_ring, link_stop};
use super::spoiler::{Shown, heard, spoiler_stop, toggle};
use super::{keyed_focus, keyed_state};
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme};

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
/// `text_editor/sources.rs`); a spoiler's words show if `reveal` (the author's own, or shown by
/// the reader).
fn run(len: usize, marks: &Marks, ink: Hsla, reveal: bool, theme: &Theme) -> TextRun {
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
        if !reveal {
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

/// What a press on a range of the line's words does.
#[derive(Debug, Clone, Copy)]
enum Target {
    Link(usize),
    Spoiler(usize),
}

/// The ranges a pointer presses, each with what it does: a hidden spoiler takes the whole of
/// its words (a link inside it waits until it shows), a link its own, and a shown spoiler what
/// is left of its words around its links.
fn targets(
    links: &[Range<usize>],
    spoilers: &[Range<usize>],
    shown: &[bool],
) -> Vec<(Range<usize>, Target)> {
    let mut out: Vec<(Range<usize>, Target)> = Vec::new();
    for (i, range) in spoilers.iter().enumerate() {
        if !shown[i] {
            out.push((range.clone(), Target::Spoiler(i)));
        }
    }
    for (i, range) in links.iter().enumerate() {
        if !hides(range, spoilers, shown) {
            out.push((range.clone(), Target::Link(i)));
        }
    }
    for (i, range) in spoilers.iter().enumerate() {
        if !shown[i] {
            continue;
        }
        let mut at = range.start;
        let mut inside: Vec<&Range<usize>> = links
            .iter()
            .filter(|l| l.start < range.end && l.end > range.start)
            .collect();
        inside.sort_by_key(|l| l.start);
        for link in inside {
            if link.start > at {
                out.push((at..link.start, Target::Spoiler(i)));
            }
            at = at.max(link.end);
        }
        if at < range.end {
            out.push((at..range.end, Target::Spoiler(i)));
        }
    }
    out
}

/// How link `range` of `text` is heard when it touches a spoiler (`None`: none, as its words):
/// as the line is (`heard`), a hidden one's words as [`super::spoiler::HIDDEN`].
fn link_heard(
    text: &str,
    range: &Range<usize>,
    spoilers: &[Range<usize>],
    shown: &[bool],
) -> Option<String> {
    let (inside, shown): (Vec<Range<usize>>, Vec<bool>) = spoilers
        .iter()
        .zip(shown)
        .filter(|(s, _)| s.start < range.end && range.start < s.end)
        .map(|(s, shown)| {
            let start = s.start.max(range.start) - range.start;
            let end = s.end.min(range.end) - range.start;
            (start..end, *shown)
        })
        .unzip();
    if inside.is_empty() {
        return None;
    }
    Some(heard(text.get(range.clone())?, &inside, &shown))
}

/// Whether a hidden spoiler (of `spoilers`, `shown` or not) covers any of `range`'s words: a
/// link there waits until every spoiler it touches shows (its words would be heard, or opened
/// unseen).
fn hides(range: &Range<usize>, spoilers: &[Range<usize>], shown: &[bool]) -> bool {
    spoilers
        .iter()
        .zip(shown)
        .any(|(s, shown)| !shown && s.start < range.end && range.start < s.end)
}

/// A line in `ink`, as one shaped text with element `id`; `path` names where its Tab stops and
/// its shown spoilers are kept. Links open the browser; spoilers show (unless `own`: the
/// author's are never hidden).
pub(super) fn line(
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
    let theme = Arc::clone(cx.theme());
    if body.text.is_empty() {
        // A blank line keeps its height.
        return div().h(theme.message_text().line_height).into_any_element();
    }
    let hiding = !own && !body.spoilers.is_empty();
    let state: Option<Entity<Shown>> =
        hiding.then(|| keyed_state(path, "spoilers".into(), window, cx, |_, _| Shown::default()));
    let shown: Vec<bool> = (0..body.spoilers.len())
        .map(|i| own || state.as_ref().is_some_and(|s| s.read(cx).is_shown(i)))
        .collect();
    let link_stops: Vec<FocusHandle> = (0..body.links.len())
        .map(|i| {
            let key = ElementId::NamedInteger(SharedString::new_static("link"), i as u64);
            keyed_focus(path, key, window, cx)
        })
        .collect();
    let spoiler_stops: Vec<FocusHandle> = if hiding {
        (0..body.spoilers.len())
            .map(|i| {
                let key = ElementId::NamedInteger(SharedString::new_static("spoiler"), i as u64);
                keyed_focus(path, key, window, cx)
            })
            .collect()
    } else {
        Vec::new()
    };
    // The ring shows as every ring does (`focus::rings_shown`), round the focused stop's words.
    let focused = link_stops
        .iter()
        .position(|f| f.is_focused(window))
        .map(|i| body.links[i].range.clone())
        .or_else(|| {
            spoiler_stops
                .iter()
                .position(|f| f.is_focused(window))
                .map(|i| body.spoilers[i].clone())
        })
        .filter(|_| crate::focus::rings_shown(window, cx));
    let mut at = 0;
    let runs: Vec<TextRun> = body
        .runs
        .iter()
        .map(|(len, marks)| {
            let reveal = own
                || !marks.spoiler
                || body
                    .spoilers
                    .iter()
                    .position(|r| r.contains(&at))
                    .is_some_and(|i| shown[i]);
            at += len;
            run(*len, marks, ink, reveal, &theme)
        })
        .collect();
    let styled = StyledText::new(body.text.clone()).with_runs(runs);
    let ring = focused.map(|range| link_ring(styled.layout().clone(), range, &theme));
    if body.links.is_empty() && !hiding {
        // Nothing to reach: a plain element (most lines), no state of its own.
        return div().min_w_0().child(styled).into_any_element();
    }
    let el = div().id(id).relative().min_w_0();
    let link_ranges: Vec<Range<usize>> = body.links.iter().map(|l| l.range.clone()).collect();
    let spoiler_ranges: &[Range<usize>] = if hiding { &body.spoilers } else { &[] };
    let (ranges, presses): (Vec<Range<usize>>, Vec<Target>) =
        targets(&link_ranges, spoiler_ranges, &shown)
            .into_iter()
            .unzip();
    // The stops in the order of their words; a link touching a hidden spoiler has none until
    // every spoiler it touches shows (its words would be heard). A stop is named as its words
    // are heard (`heard`: a hidden spoiler's words never are).
    let mut stops: Vec<(usize, u8, AnyElement)> = body
        .links
        .iter()
        .zip(&link_stops)
        .enumerate()
        .filter(|(_, (link, _))| !hides(&link.range, spoiler_ranges, &shown))
        .map(|(i, (link, focus))| {
            let url = link.url.clone();
            let open = move |_: &mut Window, cx: &mut App| cx.open_url(&url);
            let name = link_heard(&body.text, &link.range, spoiler_ranges, &shown)
                .map_or_else(|| link.words.clone(), SharedString::from);
            let stop = link_stop(i, name, focus, open, window, cx);
            (link.range.start, 1, stop)
        })
        .collect();
    if let Some(state) = &state {
        for (i, focus) in spoiler_stops.iter().enumerate() {
            let range = body.spoilers[i].clone();
            let words = &body.text.as_ref()[range.clone()];
            let state = state.clone();
            let press = move |_: &mut Window, cx: &mut App| toggle(&state, i, cx);
            let stop = spoiler_stop(i, shown[i], words, focus, press, window, cx);
            stops.push((range.start, 0, stop));
        }
    }
    stops.sort_by_key(|(at, kind, _)| (*at, *kind));
    let stops = stops.into_iter().map(|(_, _, stop)| stop);
    let links = Arc::clone(&body.links);
    let press = move |ix: usize, cx: &mut App| match presses.get(ix) {
        Some(Target::Link(i)) => {
            if let Some(link) = links.get(*i) {
                cx.open_url(&link.url);
            }
        }
        Some(Target::Spoiler(i)) => {
            if let Some(state) = &state {
                toggle(state, *i, cx);
            }
        }
        None => {}
    };
    let text: AnyElement = if shown.iter().all(|shown| *shown) {
        InteractiveText::new("text", styled)
            .on_click(ranges, move |ix, _, cx| press(ix, cx))
            .into_any_element()
    } else {
        // A spoiler hidden: the words are heard with "(spoiler)" in its place (the shaped
        // text would give a screen reader all of them), and a click finds its range itself.
        let layout = styled.layout().clone();
        div()
            .id("text")
            .role(Role::Label)
            .aria_label(heard(body.text.as_ref(), &body.spoilers, &shown))
            .on_click(move |event, _, cx| {
                let Ok(at) = layout.index_for_position(event.position()) else {
                    return;
                };
                if let Some(ix) = ranges.iter().position(|r| r.contains(&at)) {
                    press(ix, cx);
                }
            })
            .child(styled)
            .into_any_element()
    };
    el.child(text)
        .children(stops)
        .children(ring)
        .into_any_element()
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)] // one range each: a line with one link, one spoiler
mod tests {
    use super::*;

    fn kinds(out: &[(Range<usize>, Target)]) -> Vec<(Range<usize>, &'static str, usize)> {
        out.iter()
            .map(|(r, t)| match t {
                Target::Link(i) => (r.clone(), "link", *i),
                Target::Spoiler(i) => (r.clone(), "spoiler", *i),
            })
            .collect()
    }

    #[test]
    fn a_link_inside_a_hidden_spoiler_waits_until_it_shows() {
        // "see [the twist http://x] now": the spoiler 4..20, the link 13..20 inside it.
        let links = [13..20];
        let spoilers = [4..20];
        let hidden = targets(&links, &spoilers, &[false]);
        assert_eq!(kinds(&hidden), vec![(4..20, "spoiler", 0)]);
        let shown = targets(&links, &spoilers, &[true]);
        assert_eq!(
            kinds(&shown),
            vec![(13..20, "link", 0), (4..13, "spoiler", 0)]
        );
    }

    #[test]
    fn links_outside_spoilers_are_always_pressed() {
        let out = targets(&[0..4], &[6..9], &[false]);
        assert_eq!(kinds(&out), vec![(6..9, "spoiler", 0), (0..4, "link", 0)]);
        assert_eq!(kinds(&targets(&[0..4], &[], &[])), vec![(0..4, "link", 0)]);
    }

    #[test]
    fn a_link_around_a_hidden_spoiler_waits_and_is_heard_without_it() {
        // "[see ||the twist||](url)": the link 0..13, the spoiler 4..13 inside it, from after
        // the link's start (a check on its start alone would let it through).
        let text = "see the twist";
        let (links, spoilers) = ([0..13], [4..13]);
        let hidden = targets(&links, &spoilers, &[false]);
        assert_eq!(
            kinds(&hidden),
            vec![(4..13, "spoiler", 0)],
            "no link to press while any of it is hidden"
        );
        assert!(hides(&links[0], &spoilers, &[false]));
        assert_eq!(
            link_heard(text, &links[0], &spoilers, &[false]).as_deref(),
            Some("see (spoiler)")
        );
        let shown = targets(&links, &spoilers, &[true]);
        assert_eq!(kinds(&shown), vec![(0..13, "link", 0)]);
        assert!(!hides(&links[0], &spoilers, &[true]));
        assert_eq!(
            link_heard(text, &links[0], &spoilers, &[true]).as_deref(),
            Some(text)
        );
        assert_eq!(link_heard(text, &(0..3), &spoilers, &[false]), None);
    }
}
