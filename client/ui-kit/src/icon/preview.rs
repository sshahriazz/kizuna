//! The icons' registry entries and previews: a still icon in every size, colour and state, and
//! each §8.6 moment with a plate that plays it. The Gallery's Icons page shows both beside
//! every bundled glyph.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, FocusHandle, Hsla, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div,
};

use super::{Icon, IconColor, IconElement, IconMoment, IconSize, icon};
use crate::motion::MomentPlayer;
use crate::press::Specimen;
use crate::registry::{self, Component, Scope};
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The colours a still icon is shown in: those drawn on the page (not the two on solid fills).
const COLOURS: [IconColor; 9] = [
    IconColor::Primary,
    IconColor::Secondary,
    IconColor::Muted,
    IconColor::Accent,
    IconColor::Success,
    IconColor::Warning,
    IconColor::Danger,
    IconColor::Info,
    IconColor::Disabled,
];

/// A sample over its caption.
fn cell(sample: impl IntoElement, caption: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.space.s1_5)
        .child(sample)
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(caption.into()),
        )
}

/// A captioned row of samples.
fn row(title: &'static str, cells: impl IntoIterator<Item = Div>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s2)
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(title),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .gap(theme.space.s4)
                .children(cells),
        )
}

impl Component for IconElement {
    const NAME: &'static str = "Icon";
    const SCOPE: Scope = Scope::Foundation;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "One Phosphor glyph in the identity's weight, at a size \
        token, in a colour token (docs/04 §8): every size, the colours drawn on a page, the \
        marks in their weight, the active set off and on, a collapsed chevron and the two \
        loops while waiting. Decoration unless it is given a name.";

    fn preview(_: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let sizes =
            IconSize::ALL.map(|size| cell(icon(Icon::Bell).icon_size(size), size.token(), t));
        let colours = COLOURS.map(|color| cell(icon(Icon::Bell).color(color), color.token(), t));
        let marks = [Icon::Check, Icon::X, Icon::Plus, Icon::Minus, Icon::Dots]
            .map(|mark| cell(icon(mark), mark.name(), t));
        let active = [Icon::Pin, Icon::Bookmark].into_iter().flat_map(|glyph| {
            [false, true].map(|on| {
                let color = if on {
                    IconColor::Accent
                } else {
                    IconColor::Secondary
                };
                let state = if on { "on" } else { "off" };
                let sample = icon(glyph).active(on).color(color).icon_size(IconSize::Lg);
                cell(sample, format!("{}, {state}", glyph.name()), t)
            })
        });
        // On the solid fills (§8.3): the send button's glyph and a danger action's.
        let solid = |glyph: Icon, size: IconSize, color: IconColor, fill: Hsla| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(t.size.icon_button)
                .rounded(t.radius.icon_button)
                .bg(fill)
                .child(icon(glyph).icon_size(size).color(color))
        };
        let fills = [
            cell(
                solid(
                    Icon::Send,
                    IconSize::Send,
                    IconColor::OnAccent,
                    t.colors.accent_solid,
                ),
                IconColor::OnAccent.token(),
                t,
            ),
            cell(
                solid(
                    Icon::Trash,
                    IconSize::Control,
                    IconColor::OnDanger,
                    t.colors.danger_solid,
                ),
                IconColor::OnDanger.token(),
                t,
            ),
        ];
        let states = [
            cell(icon(Icon::Chevron), "chevron", t),
            cell(icon(Icon::Chevron).collapsed(true), "chevron, collapsed", t),
            cell(icon(Icon::Loader).waiting(true), "loader, waiting", t),
            cell(icon(Icon::Search).waiting(true), "search, waiting", t),
            cell(
                icon(Icon::Lock).label("icon-preview-private", "Private"),
                "lock, named",
                t,
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("Sizes", sizes, t))
            .child(row("Colours", colours, t))
            .child(row("On solid fills", fills, t))
            .child(row("Marks, in the mark weight", marks, t))
            .child(row("The active set, off and on", active, t))
            .child(row("States", states, t))
            .into_any_element()
    }
}

/// One moment in the preview: its plate's label, and the icon's demo state.
#[derive(Clone, Copy)]
enum Demo {
    Send,
    Inbox,
    Bell,
    Check,
    Copy,
    Chevron,
    Pin,
    Bookmark,
}

const DEMOS: [(Demo, &str); 8] = [
    (Demo::Send, "Send"),
    (Demo::Inbox, "Land in the inbox"),
    (Demo::Bell, "Mute or unmute"),
    (Demo::Check, "Tick or untick"),
    (Demo::Copy, "Copy"),
    (Demo::Chevron, "Collapse or expand"),
    (Demo::Pin, "Pin or unpin"),
    (Demo::Bookmark, "Save or unsave"),
];

impl Demo {
    const fn icon(self) -> Icon {
        match self {
            Self::Send => Icon::Send,
            Self::Inbox => Icon::Inbox,
            Self::Bell => Icon::Bell,
            Self::Check => Icon::Check,
            Self::Copy => Icon::Copy,
            Self::Chevron => Icon::Chevron,
            Self::Pin => Icon::Pin,
            Self::Bookmark => Icon::Bookmark,
        }
    }
}

/// The preview's state across frames: each moment's view, its plate's focus, and the toggles.
struct Moments {
    views: Vec<Entity<IconMoment>>,
    focus: Vec<FocusHandle>,
    checked: bool,
    collapsed: bool,
}

/// Plays `demo` on `view`.
fn play(demo: Demo, view: &Entity<IconMoment>, state: &Entity<Moments>, cx: &mut App) {
    let (checked, collapsed) = state.update(cx, |s, _| {
        match demo {
            Demo::Check => s.checked = !s.checked,
            Demo::Chevron => s.collapsed = !s.collapsed,
            _ => {}
        }
        (s.checked, s.collapsed)
    });
    view.update(cx, |moment, cx| match demo {
        Demo::Send => moment.sent(cx),
        Demo::Inbox => moment.landed(cx),
        Demo::Bell => {
            let muted = moment.shown() == Icon::BellOff;
            moment.set_muted(!muted, cx);
        }
        Demo::Check => moment.set_checked(checked, cx),
        Demo::Copy => moment.copied(cx),
        Demo::Chevron => moment.set_collapsed(collapsed, cx),
        Demo::Pin | Demo::Bookmark => {
            let on = moment.is_active();
            moment.set_active(!on, cx);
        }
    });
}

impl Component for IconMoment {
    const NAME: &'static str = "Icon moment";
    const SCOPE: Scope = Scope::Foundation;
    const STATUS: registry::Status = registry::Status::Draft;
    const DESCRIPTION: &'static str = "An icon in a leaf view of its own that moves at one \
        moment (docs/04 §8.6): send, the inbox's dip, the bell, a check, copied, a chevron, \
        pin and save. Each plate plays its moment; under reduce motion they tint or show their \
        end at once.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let state = window.use_keyed_state("icon-moments", cx, |_, cx| Moments {
            views: DEMOS
                .iter()
                .map(|(demo, _)| {
                    let glyph = demo.icon();
                    cx.new(|_| IconMoment::new(glyph, MomentPlayer::new()).icon_size(IconSize::Lg))
                })
                .collect(),
            focus: DEMOS
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            checked: true,
            collapsed: false,
        });
        let (views, focus) = {
            let s = state.read(cx);
            (s.views.clone(), s.focus.clone())
        };
        let theme = Arc::clone(cx.theme());
        let items = DEMOS.iter().zip(views.into_iter().zip(focus)).map(
            |((demo, label), (view, handle))| {
                let (demo, target, state) = (*demo, view.clone(), state.clone());
                let plate = Specimen::new(SharedString::from(format!("moment-{label}")), *label)
                    .focusable(&handle)
                    .on_click(move |_, _, cx| play(demo, &target, &state, cx));
                div()
                    .flex()
                    .items_center()
                    .gap(theme.space.s3)
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .w(theme.size.icon_button)
                            .child(view),
                    )
                    .child(plate)
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s3)
            .children(items)
            .into_any_element()
    }
}
