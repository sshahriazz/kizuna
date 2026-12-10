//! The Gallery pages of segmented controls and tabs: live ones the page keeps the choice of,
//! every state held still beside them (hover, pressed, focus), and disabled.

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use super::{SegmentedControl, Tabs, segment, segmented, tab, tabs};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::icon::Icon;
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::Disableable as _;

/// The values the segmented page keeps.
struct Modes {
    mode: usize,
    density: usize,
}

/// The mode control, with element `id`: light, dark, or as the system.
fn mode(id: &str) -> SegmentedControl {
    segmented(id.to_owned(), "Mode")
        .child(segment("Light").icon(Icon::Sun))
        .child(segment("Dark").icon(Icon::Moon))
        .child(segment("System").icon(Icon::DeviceDesktop))
}

impl Component for SegmentedControl {
    const NAME: &'static str = "Segmented control";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One of two to four short options side by side, the \
        chosen one raised (docs/04 §9.2): a mode, a contrast, a density, a text size. The plate \
        moves to the new choice on a spring. With icons, every state, with an unavailable \
        option, and disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let modes = window.use_keyed_state("segmented-preview", cx, |_, _| Modes {
            mode: 2,
            density: 0,
        });
        let (chosen_mode, density) = {
            let m = modes.read(cx);
            (m.mode, m.density)
        };
        let (a, b) = (modes.clone(), modes);
        let live =
            mode("segmented-live")
                .chosen(Some(chosen_mode))
                .on_change(move |i, window, cx| {
                    a.update(cx, |m, _| m.mode = i);
                    window.refresh();
                });
        let densities = segmented("segmented-density", "Density")
            .child(segment("Comfortable"))
            .child(segment("Compact"))
            .child(segment("Dense").disabled(true))
            .chosen(Some(density))
            .on_change(move |i, window, cx| {
                b.update(cx, |m, _| m.density = i);
                window.refresh();
            });
        let held = Held::ALL.map(|held| {
            mode(&format!("segmented-{}", held.name()))
                .chosen(Some(0))
                .held(held)
        });
        let disabled = mode("segmented-disabled").chosen(Some(1)).disabled(true);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("With icons", [live], t))
            .child(row("Words only, one option unavailable", [densities], t))
            .child(row("Hover, pressed, focus", held, t))
            .child(row("Disabled", [disabled], t))
            .into_any_element()
    }
}

/// The tabs the tabs page keeps selected.
struct Selected {
    sections: usize,
    settings: usize,
}

/// The channel's tabs, with element `id`.
fn sections(id: &str) -> Tabs {
    tabs(id.to_owned(), "Channel sections")
        .child(tab("Messages").icon(Icon::Hash))
        .child(tab("Pinned").icon(Icon::Pin).count(3))
        .child(tab("Files").icon(Icon::Paperclip))
        .child(tab("Members").icon(Icon::Users).count(12))
}

impl Component for Tabs {
    const NAME: &'static str = "Tabs";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "The sections of a pane or page (docs/04 §9.2): the \
        selected tab's bar moves to the next on a spring, fitting its width. With icons and \
        counts, words only with an unavailable tab, and every state.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let selected = window.use_keyed_state("tabs-preview", cx, |_, _| Selected {
            sections: 0,
            settings: 1,
        });
        let (index, setting) = {
            let s = selected.read(cx);
            (s.sections, s.settings)
        };
        let (a, b) = (selected.clone(), selected);
        let live = sections("tabs-live")
            .selected(index)
            .on_change(move |i, window, cx| {
                a.update(cx, |s, _| s.sections = i);
                window.refresh();
            });
        let words = tabs("tabs-words", "Settings sections")
            .child(tab("Profile"))
            .child(tab("Appearance"))
            .child(tab("Billing").disabled(true))
            .selected(setting)
            .on_change(move |i, window, cx| {
                b.update(cx, |s, _| s.settings = i);
                window.refresh();
            });
        let held = Held::ALL.map(|held| {
            div().w_full().child(
                sections(&format!("tabs-{}", held.name()))
                    .selected(1)
                    .held(held),
            )
        });
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row(
                "With icons and counts",
                [div().w_full().child(live)],
                t,
            ))
            .child(row(
                "Words only, one tab unavailable",
                [div().w_full().child(words)],
                t,
            ))
            .child(row("Hover, pressed, focus", held, t))
            .into_any_element()
    }
}
