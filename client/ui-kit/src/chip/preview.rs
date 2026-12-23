//! The Gallery pages of chips and reaction chips: live ones the page keeps the value of, every
//! state held still beside them (hover, pressed, focus), and disabled.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FocusHandle, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div,
};

use super::{
    Chip, ReactionChip, add_reaction_chip, filter_chip, picker_chip, reaction_chip, removable_chip,
};
use crate::avatar::preview::people;
use crate::button::preview::{row, stops};
use crate::emoji::ReactionMotion;
use crate::icon::Icon;
use crate::press::{Held, Popup};
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _, ToggleState, Toggleable as _};
use crate::{ActiveTheme as _, Theme};

/// The next Tab stop (the preview counts them, so there is always one).
fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

/// A column of captioned rows, `space-6` apart.
fn page(rows: impl IntoIterator<Item = Div>, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s6)
        .children(rows)
        .into_any_element()
}

/// The live filter chips: their label, icon and emoji.
const FILTERS: [(&str, Option<Icon>, Option<&str>); 4] = [
    ("Has file", Some(Icon::Paperclip), None),
    ("Mentions me", Some(Icon::At), None),
    ("This week", Some(Icon::Calendar), None),
    ("Bug", None, Some("🐛")),
];

/// The values the chip page keeps: each live filter chip's, and who is still chosen.
struct Chips {
    filters: [ToggleState; 4],
    chosen: Vec<usize>,
}

/// Live Tab stops in the chip preview: the filters, then the chosen people.
const CHIP_STOPS: usize = 7;

/// A filter chip from [`FILTERS`].
fn filter(id: impl Into<SharedString>, i: usize) -> Chip {
    let (label, icon, emoji) = FILTERS[i % FILTERS.len()];
    let id: SharedString = id.into();
    let chip = filter_chip(id, label);
    let chip = match icon {
        Some(icon) => chip.icon(icon),
        None => chip,
    };
    match emoji {
        Some(emoji) => chip.emoji(emoji),
        None => chip,
    }
}

impl Component for Chip {
    const NAME: &'static str = "Chip";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A filter you turn on and off, one whose value you pick \
        from what it opens, or someone you chose that a press removes (docs/04 §9.7). On, a filter shows a check as well as its accent; the \
        check takes the place of its icon, so the chip keeps its width. Every state, and \
        disabled.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("chip-preview-focus", CHIP_STOPS, window, cx);
        let state = window.use_keyed_state("chip-preview", cx, |_, _| Chips {
            filters: [
                ToggleState::On,
                ToggleState::Off,
                ToggleState::Off,
                ToggleState::On,
            ],
            chosen: vec![0, 1, 2],
        });
        let (values, chosen) = {
            let s = state.read(cx);
            (s.filters, s.chosen.clone())
        };
        let live: Vec<Chip> = (0..FILTERS.len())
            .map(|i| {
                let state = state.clone();
                filter(format!("chip-live-{i}"), i)
                    .toggle_state(values[i])
                    .focusable(&next(&mut stops, cx))
                    .on_toggle(move |value, window, cx| {
                        state.update(cx, |s, _| s.filters[i] = value);
                        window.refresh();
                    })
            })
            .collect();
        let people = people();
        let picked: Vec<Chip> = chosen
            .iter()
            .map(|&index| {
                let state = state.clone();
                let person = &people[index % people.len()];
                removable_chip(format!("chip-chosen-{index}"), person.name().clone())
                    .face(person)
                    .focusable(&next(&mut stops, cx))
                    .on_click(move |_, window, cx| {
                        state.update(cx, |s, _| s.chosen.retain(|c| *c != index));
                        window.refresh();
                    })
            })
            .collect();
        let held = |value: ToggleState, name: &str| {
            Held::ALL.map(|held| {
                filter(format!("chip-{name}-{}", held.name()), 0)
                    .toggle_state(value)
                    .held(held)
            })
        };
        let [mei, ..] = &people;
        let picker = |id: String, value: Option<SharedString>| {
            picker_chip(id, "From")
                .icon(Icon::User)
                .unset("Anyone")
                .value(value)
                .popup(Popup::Dialog, false)
        };
        let pickers = [
            picker("chip-picker-unset".into(), None),
            picker("chip-picker-set".into(), Some(mei.name().clone())),
        ];
        let picker_held =
            Held::ALL.map(|held| picker(format!("chip-picker-{}", held.name()), None).held(held));
        let removable_held = Held::ALL.map(|held| {
            removable_chip(
                format!("chip-removable-{}", held.name()),
                mei.name().clone(),
            )
            .face(mei)
            .held(held)
        });
        let disabled = [
            filter("chip-disabled-off", 1).disabled(true),
            filter("chip-disabled-on", 0)
                .toggle_state(ToggleState::On)
                .disabled(true),
            removable_chip("chip-disabled-removable", mei.name().clone())
                .face(mei)
                .disabled(true),
        ];
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        page(
            [
                row("Filters: on, off, off, on (a forum tag)", live, t),
                row("Chosen people: press one to remove it", picked, t),
                row(
                    "Off: hover, pressed, focus",
                    held(ToggleState::Off, "off"),
                    t,
                ),
                row("On: hover, pressed, focus", held(ToggleState::On, "on"), t),
                row(
                    "Picked from what it opens: nothing yet, and set",
                    pickers,
                    t,
                ),
                row("Picked: hover, pressed, focus", picker_held, t),
                row("Removable: hover, pressed, focus", removable_held, t),
                row("Disabled: off, on, removable", disabled, t),
            ],
            t,
        )
    }
}

/// The live reactions: the emoji, its name, and how many others reacted with it.
const REACTIONS: [(&str, &str, u32); 4] = [
    ("🎉", "party popper", 1_203),
    ("👍", "thumbs up", 2),
    ("❤️", "red heart", 12),
    ("é", "é", 1),
];

/// The values the reaction page keeps: whether each live reaction is yours, and its motion.
struct Reactions {
    yours: [bool; 4],
    motions: [ReactionMotion; 4],
}

/// Live Tab stops in the reaction preview: the reactions, then the add chip.
const REACTION_STOPS: usize = 6;

/// Who reacted, as the chip's description says it: "N people reacted with name", or with you
/// among them (the app names up to six people; the page counts them).
fn reactors(name: &str, count: u32, yours: bool) -> SharedString {
    match (count, yours) {
        (1, true) => format!("You reacted with {name}").into(),
        (2, true) => format!("1 other and you reacted with {name}").into(),
        (_, true) => format!("{} others and you reacted with {name}", count - 1).into(),
        (1, false) => format!("1 person reacted with {name}").into(),
        _ => format!("{count} people reacted with {name}").into(),
    }
}

impl Component for ReactionChip {
    const NAME: &'static str = "Reaction chip";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An emoji and how many reacted with it, under a message \
        (docs/04 §9.6): a toggle, pressed when the reaction is yours; then the chip that adds \
        one, disabled at 20 with the reason. Counts are exact to 999, then in thousands. Adding \
        your reaction pops its emoji, bursts and plays it; the pointer resting on a chip loops \
        its emoji and shows who reacted.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("reaction-preview-focus", REACTION_STOPS, window, cx);
        let state = window.use_keyed_state("reaction-preview", cx, |_, _| Reactions {
            yours: [true, false, false, false],
            motions: std::array::from_fn(|_| ReactionMotion::settled()),
        });
        let (yours, motions) = {
            let s = state.read(cx);
            (s.yours, s.motions.clone())
        };
        let mut live: Vec<ReactionChip> = REACTIONS
            .iter()
            .enumerate()
            .map(|(i, &(emoji, name, others))| {
                let state = state.clone();
                // The page keeps whether you reacted; the others stay.
                let count = others + u32::from(yours[i]);
                let motion = motions[i].clone();
                reaction_chip(format!("reaction-live-{i}"), emoji, name, count)
                    .toggle_state(yours[i])
                    .description(reactors(name, count, yours[i]))
                    .tooltip(reactors(name, count, yours[i]))
                    .focusable(&next(&mut stops, cx))
                    .motion(&motions[i])
                    .on_toggle(move |value, window, cx| {
                        if value.is_on() {
                            motion.you_added(cx.background_executor().now());
                        }
                        state.update(cx, |s, _| s.yours[i] = value.is_on());
                        window.refresh();
                    })
            })
            .collect();
        live.push(
            add_reaction_chip("reaction-add")
                .focusable(&next(&mut stops, cx))
                .on_click(|_, _, _| {}),
        );
        let held = |value: bool, name: &str| {
            Held::ALL.map(|held| {
                reaction_chip(
                    format!("reaction-{name}-{}", held.name()),
                    "🎉",
                    "party popper",
                    4,
                )
                .toggle_state(value)
                .held(held)
            })
        };
        let add_held = Held::ALL
            .map(|held| add_reaction_chip(format!("reaction-add-{}", held.name())).held(held));
        let counts = [999, 1_000, 1_204, 9_999, 12_345]
            .map(|count| reaction_chip(format!("reaction-count-{count}"), "👀", "eyes", count));
        let full = [
            reaction_chip("reaction-disabled", "👍", "thumbs up", 2).disabled(true),
            add_reaction_chip("reaction-add-full")
                .description("A message can have up to 20 different reactions.")
                .focusable(&next(&mut stops, cx))
                .reachable_when_disabled()
                .disabled(true),
        ];
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        page(
            [
                row(
                    "Yours, others', and an emoji the build doesn't know; add",
                    live,
                    t,
                ),
                row("Others': hover, pressed, focus", held(false, "others"), t),
                row("Yours: hover, pressed, focus", held(true, "yours"), t),
                row("Add: hover, pressed, focus", add_held, t),
                row("999, 1,000, 1,204, 9,999 and 12,345", counts, t),
                row(
                    "Disabled, and the add chip at 20 (still reachable)",
                    full,
                    t,
                ),
            ],
            t,
        )
    }
}
