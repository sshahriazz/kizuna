//! The Gallery pages of list boxes and selects: a short list box with a disabled option and a
//! long one that scrolls, each on a menu surface; selects with a value, a placeholder, an
//! error, disabled, and hover, pressed and focus held still.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, Entity, IntoElement, ParentElement as _, Styled as _, Window, div,
};

use super::entry::{ListOption, option};
use super::list_box::{ListBox, keyed_state, list_box};
use super::panel::{self, Width};
use super::select::{Select, select};
use crate::button::preview::row;
use crate::icon::Icon;
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::Disableable as _;
use crate::{ActiveTheme as _, Theme};

/// A thread list's sort order.
fn sorts() -> Vec<ListOption> {
    vec![
        option("Newest first").icon(Icon::Clock),
        option("Oldest first"),
        option("Most replies").detail("Threads with the most replies first"),
        option("Most reactions")
            .detail("Coming soon")
            .disabled(true),
    ]
}

/// More languages than a menu shows at once: the list scrolls.
const LANGUAGES: [&str; 14] = [
    "Deutsch",
    "English (UK)",
    "English (US)",
    "Español",
    "Français",
    "Italiano",
    "Nederlands",
    "Polski",
    "Português",
    "Svenska",
    "Türkçe",
    "Ελληνικά",
    "中文",
    "日本語",
];

fn languages() -> Vec<ListOption> {
    LANGUAGES.into_iter().map(option).collect()
}

/// When a status clears itself.
fn clear_after() -> Vec<ListOption> {
    ["Don't clear", "30 minutes", "1 hour", "Today", "This week"]
        .into_iter()
        .map(option)
        .collect()
}

/// `content` on a menu surface, as a select's list would be.
fn on_surface(content: impl IntoElement, theme: &Theme) -> Div {
    panel::surface(
        content,
        Width::List {
            min: theme.layout.menu_list_width,
        },
        theme,
    )
}

impl Component for ListBox {
    const NAME: &'static str = "List box";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A list of options with focus staying on the list \
        (docs/04 §9.9, §10.3): its current row is bg-hover and the list's active descendant, \
        the chosen option has check. ↑ ↓ Home End and a typed letter move the current row, \
        Enter, Space or a click chooses it; a disabled option is reachable and does nothing. A \
        select's list is one, in a menu.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let sort = keyed_state("list-box-preview-sort", sorts, Some(0), window, cx);
        let language = keyed_state("list-box-preview-language", languages, Some(2), window, cx);
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Sort by: an icon, second lines, a disabled option",
                [on_surface(
                    list_box("list-box-sort", "Sort by", &sort),
                    &theme,
                )],
                &theme,
            ))
            .child(row(
                "Language: taller than a menu, so it scrolls",
                [on_surface(
                    list_box("list-box-language", "Language", &language),
                    &theme,
                )],
                &theme,
            ))
            .into_any_element()
    }
}

/// A select's value, kept across frames under `key`.
fn value(
    key: &'static str,
    start: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Option<usize>> {
    window.use_keyed_state(key, cx, move |_, _| start)
}

/// A live select over `options`, its value kept under `key`.
fn live(
    key: &'static str,
    label: &'static str,
    options: Vec<ListOption>,
    start: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Select {
    let chosen = value(key, start, window, cx);
    let shown = *chosen.read(cx);
    select(key, label, options)
        .value(shown)
        .on_change(move |index, _, cx| {
            chosen.update(cx, |value, cx| {
                *value = Some(index);
                cx.notify();
            });
        })
}

impl Component for Select {
    const NAME: &'static str = "Select";
    const SCOPE: Scope = Scope::Choices;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "One choice from a list (docs/04 §9.2): a secondary \
        button showing its value and chevron, named \"Label: value\". Enter, Space, ↑ ↓, Home, \
        End or a typed letter open its options under it, as wide as it at least; choosing one \
        closes them and focus is back on the select.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let width = theme.layout.menu_list_width;
        let sized = |sample: Select| div().w(width).child(sample);
        let samples = [
            live("select-sort", "Sort", sorts(), Some(0), window, cx),
            live("select-language", "Language", languages(), None, window, cx)
                .placeholder("Choose a language"),
            live(
                "select-clear-after",
                "Clear after",
                clear_after(),
                None,
                window,
                cx,
            )
            .placeholder("Choose when")
            .error(true),
            select("select-sort-disabled", "Sort", sorts())
                .value(Some(0))
                .disabled(true),
        ]
        .map(sized);
        let held = Held::ALL.map(|held| {
            sized(
                select(format!("select-held-{}", held.name()), "Sort", sorts())
                    .value(Some(0))
                    .held(held),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: a value, a placeholder, an error, disabled",
                samples,
                &theme,
            ))
            .child(row("Held still: hover, pressed, focus", held, &theme))
            .into_any_element()
    }
}
