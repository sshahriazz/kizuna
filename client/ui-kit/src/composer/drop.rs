//! Dropping files on a pane (docs/04 §9.3 "Dropping files"): while files from another app are
//! dragged over the pane, a card covers it and says what letting go does: `accent-subtle` with
//! an `accent-text` edge at `line-strong`, `paperclip` and "Drop to attach to #design"; or, where
//! files can't be added, `bg-sunken` with `border-subtle`, `eye` and why ("You can read #deploys
//! but not post."), and letting go there does nothing.
//!
//! It is for the pointer alone: `paperclip` and Paste do the same from the keyboard, so the card
//! is no node screen readers meet. Nothing is read while the files are dragged or dropped: the
//! pane's owner gets where they are.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, ElementId, ExternalPaths, InteractiveElement as _, IntoElement,
    MouseMoveEvent, ParentElement as _, PlatformInput, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::part_id;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a pane says to files dragged over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropping {
    /// They can be dropped here: "Drop to attach to #design".
    Takes(SharedString),
    /// They can't, and why.
    Refuses(SharedString),
}

/// Makes `pane` take files dropped on it, as `dropping` says; `on_drop` gets where they are (it
/// isn't called where they are refused). Call it once the pane has its children: the card is
/// drawn over them.
#[must_use]
pub fn file_drop(
    pane: Stateful<Div>,
    id: impl Into<ElementId>,
    dropping: &Dropping,
    on_drop: impl Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let id = id.into();
    let card = div()
        .id(part_id(&id, "drop"))
        .absolute()
        .inset_0()
        .p(cx.theme().space.s2)
        .invisible()
        .drag_over::<ExternalPaths>(|style, _, _, _| style.visible())
        .child(card(dropping, cx.theme()));
    let pane = pane
        .relative()
        .on_drag_move::<ExternalPaths>(|drag, window, cx| point_again(&drag.event, window, cx));
    match dropping {
        // The card takes them while it shows, whatever it covers; the pane, those let go before
        // it was first drawn.
        Dropping::Takes(_) => {
            let on_drop = Rc::new(on_drop);
            let first = Rc::clone(&on_drop);
            let card = card.on_drop::<ExternalPaths>(move |paths, window, cx| {
                on_drop(paths.paths().to_vec(), window, cx);
            });
            pane.child(card)
                .on_drop::<ExternalPaths>(move |paths, window, cx| {
                    first(paths.paths().to_vec(), window, cx);
                })
        }
        Dropping::Refuses(_) => pane.child(card),
    }
}

/// While the last input was a key, GPUI hovers nothing, and files dragged in from another app
/// don't count as the pointer moving: someone who typed and then dropped a file got no card and
/// no file. The first drag over the window counts as a move of the pointer here.
fn point_again(moved: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
    if !window.last_input_was_keyboard() {
        return;
    }
    let moved = moved.clone();
    window.defer(cx, move |window, cx| {
        // Another pane on screen may have said so by now.
        if window.last_input_was_keyboard() && cx.has_active_drag() {
            window.dispatch_event(PlatformInput::MouseMove(moved), cx);
        }
    });
}

/// The card itself, filling what it is in.
fn card(dropping: &Dropping, theme: &Theme) -> AnyElement {
    let (c, s) = (&theme.colors, &theme.space);
    let (glyph, words, fill, edge, text, ink) = match dropping {
        Dropping::Takes(words) => (
            Icon::Paperclip,
            words,
            c.accent_subtle,
            c.accent_text,
            c.text_primary,
            IconColor::Accent,
        ),
        Dropping::Refuses(words) => (
            Icon::Eye,
            words,
            c.bg_sunken,
            c.border_subtle,
            c.text_muted,
            IconColor::Muted,
        ),
    };
    div()
        // On the part drawn only while files are over the pane.
        .debug_selector(|| "file-drop".into())
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(s.s2)
        .p(s.s4)
        .bg(fill)
        .border(theme.line.strong)
        .border_color(edge)
        .rounded(theme.radius.lg)
        .child(icon(glyph).icon_size(IconSize::Md).color(ink))
        .child(
            div()
                .min_w_0()
                .type_style(&theme.text.label)
                .text_color(text)
                .child(words.clone()),
        )
        .into_any_element()
}

/// The card held still, as while files are over it (the Gallery).
pub(super) fn still_card(dropping: &Dropping, height: gpui::Pixels, cx: &App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let words = match dropping {
        Dropping::Takes(words) | Dropping::Refuses(words) => words.clone(),
    };
    div()
        .id(ElementId::Name(words.clone()))
        .role(gpui::Role::Image)
        .aria_label(words)
        .w_full()
        .h(height)
        .child(card(dropping, &theme))
        .into_any_element()
}
