//! The Gallery pages of buttons and icon buttons: every style in every state (hover, pressed
//! and focus held still beside the live ones), both sizes, icons, toggles, joined buttons and
//! the send button. [`row`] and [`stops`] are shared with the other §9.1 previews.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, FocusHandle, IntoElement, ParentElement as _,
    SharedString, Styled as _, Window, div,
};

use super::{Button, ButtonStyle, IconButton, IconButtonSize, button, icon_button, joined};
use crate::icon::{Icon, IconMoment};
use crate::motion::MomentPlayer;
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::traits::{Clickable as _, Disableable as _, Sizable as _, Size, Toggleable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A captioned row of samples, wrapping when narrow.
pub(crate) fn row(
    title: impl Into<SharedString>,
    items: impl IntoIterator<Item = impl IntoElement>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s2)
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(title.into()),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space.s3)
                .children(items),
        )
}

/// `count` Tab stops kept across frames under `key`, handed out in order.
pub(crate) fn stops(
    key: &'static str,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> std::vec::IntoIter<FocusHandle> {
    let focus = window.use_keyed_state(key, cx, |_, cx| {
        (0..count)
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect::<Vec<FocusHandle>>()
    });
    focus.read(cx).clone().into_iter()
}

/// The next Tab stop (the preview counts them, so there is always one).
fn next(stops: &mut impl Iterator<Item = FocusHandle>, cx: &mut App) -> FocusHandle {
    stops.next().unwrap_or_else(|| cx.focus_handle())
}

/// The destructive ghost ("Remove link"): live at rest, hover, pressed and focus held still,
/// disabled.
fn destructive_row(
    stops: &mut impl Iterator<Item = FocusHandle>,
    theme: &Theme,
    cx: &mut App,
) -> Div {
    let make = |state: &str| {
        button(format!("button-destructive-{state}"), "Remove link")
            .variant(ButtonStyle::Ghost)
            .destructive()
    };
    let mut items: Vec<Button> = vec![make("rest").focusable(&next(stops, cx))];
    items.extend(Held::ALL.map(|held| make(held.name()).held(held)));
    items.push(make("disabled").disabled(true));
    row(
        "Ghost, destructive: rest, hover, pressed, focus, disabled",
        items,
        theme,
    )
}

/// One style's row: live at rest, hover, pressed and focus held still, disabled, loading.
fn style_row(
    style: ButtonStyle,
    stops: &mut impl Iterator<Item = FocusHandle>,
    theme: &Theme,
    cx: &mut App,
) -> Div {
    let name = style.name();
    let id = |state: &str| SharedString::from(format!("button-{name}-{state}"));
    let make = |state: &str| button(id(state), name).variant(style);
    let mut items: Vec<Button> = vec![make("rest").focusable(&next(stops, cx))];
    items.extend(Held::ALL.map(|held| make(held.name()).held(held)));
    items.push(make("disabled").disabled(true));
    items.push(make("loading").loading(true).focusable(&next(stops, cx)));
    row(
        format!("{name}: rest, hover, pressed, focus, disabled, loading"),
        items,
        theme,
    )
}

/// Live Tab stops in the button preview.
const BUTTON_STOPS: usize = 26;

impl Component for Button {
    const NAME: &'static str = "Button";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "An action, named by what it does (docs/04 §9.1): \
        primary for the one main action, secondary beside it, soft inside toned and raised \
        surfaces, ghost in headers and footers (destructive, in `danger-text`, when it takes \
        away something that can be put back), danger to confirm what can't be undone. Every \
        state, both sizes, icons, toggles and joined buttons.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("button-preview-focus", BUTTON_STOPS, window, cx);
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let mut styles: Vec<Div> = ButtonStyle::ALL
            .into_iter()
            .map(|style| style_row(style, &mut stops, t, cx))
            .collect();
        styles.insert(4, destructive_row(&mut stops, t, cx));
        let small: Vec<Button> = ButtonStyle::ALL
            .into_iter()
            .map(|style| {
                button(format!("button-small-{}", style.name()), style.name())
                    .variant(style)
                    .size(Size::Small)
                    .focusable(&next(&mut stops, cx))
            })
            .collect();
        let icons = [
            button("button-icon-new", "New channel")
                .variant(ButtonStyle::Primary)
                .icon(Icon::Plus)
                .focusable(&next(&mut stops, cx)),
            button("button-icon-open", "Open in browser")
                .variant(ButtonStyle::Ghost)
                .icon_after(Icon::ExternalLink)
                .focusable(&next(&mut stops, cx)),
            button("button-icon-retry", "Try again")
                .variant(ButtonStyle::Soft)
                .icon(Icon::Refresh)
                .focusable(&next(&mut stops, cx)),
        ];
        let toggles = [
            (ButtonStyle::Ghost, false),
            (ButtonStyle::Ghost, true),
            (ButtonStyle::Secondary, false),
            (ButtonStyle::Secondary, true),
        ]
        .map(|(style, on)| {
            let state = if on { "on" } else { "off" };
            button(format!("button-toggle-{}-{state}", style.name()), "Members")
                .variant(style)
                .icon(Icon::Users)
                .toggle_state(on)
                .focusable(&next(&mut stops, cx))
                .on_click(|_, _, _| {})
        });
        let days = ["Previous", "Today", "Next"].map(|day| {
            button(format!("button-joined-{day}"), day).focusable(&next(&mut stops, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .children(styles)
            .child(row("Small", small, t))
            .child(row("With an icon, before or after", icons, t))
            .child(row("Toggle buttons, off and on", toggles, t))
            .child(row("Joined", [joined("button-joined", "Day", days)], t))
            .into_any_element()
    }
}

/// The icon buttons that hold moments: pin and copy, kept across frames.
struct Moments {
    pin: Entity<IconMoment>,
    copy: Entity<IconMoment>,
}

/// Live Tab stops in the icon button preview.
const ICON_STOPS: usize = 9;

impl Component for IconButton {
    const NAME: &'static str = "Icon button";
    const SCOPE: Scope = Scope::Actions;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A square button showing one icon, named for screen \
        readers and its tooltip (docs/04 §9.1): in headers and panes, composer tools and \
        toolbars; a toggle that is on; the send button; and icons whose moment plays when \
        pressed (pin, copy).";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let mut stops = stops("icon-button-preview-focus", ICON_STOPS, window, cx);
        let moments = window.use_keyed_state("icon-button-moments", cx, |_, cx| {
            let size = IconButtonSize::Default.icon();
            Moments {
                pin: cx.new(|_| IconMoment::new(Icon::Pin, MomentPlayer::new()).icon_size(size)),
                copy: cx.new(|_| IconMoment::new(Icon::Copy, MomentPlayer::new()).icon_size(size)),
            }
        });
        let (pin, copy) = {
            let m = moments.read(cx);
            (m.pin.clone(), m.copy.clone())
        };
        let theme = Arc::clone(cx.theme());
        let t = &theme;
        let make = |state: &str| icon_button(format!("icon-button-{state}"), Icon::Bell, "Mute");
        let mut states: Vec<IconButton> = vec![make("rest").focusable(&next(&mut stops, cx))];
        states.extend(Held::ALL.map(|held| make(held.name()).held(held)));
        states.push(make("disabled").disabled(true));
        let sizes = [
            (IconButtonSize::Default, Icon::Users, "Members"),
            (IconButtonSize::Small, Icon::Paperclip, "Attach a file"),
            (IconButtonSize::Tool, Icon::Reply, "Reply"),
        ]
        .map(|(size, glyph, label)| {
            icon_button(format!("icon-button-size-{label}"), glyph, label)
                .box_size(size)
                .focusable(&next(&mut stops, cx))
        });
        let toggles = [false, true].map(|on| {
            icon_button(format!("icon-button-saved-{on}"), Icon::Bookmark, "Save")
                .toggle_state(on)
                .focusable(&next(&mut stops, cx))
        });
        let pinned = pin.read(cx).is_active();
        let pin_target = pin.clone();
        let copy_target = copy.clone();
        let moving = [
            icon_button("icon-button-pin", Icon::Pin, "Pin")
                .moment(pin)
                .toggle_state(pinned)
                .focusable(&next(&mut stops, cx))
                .on_click(move |_, window, cx| {
                    pin_target.update(cx, |m, cx| {
                        let on = m.is_active();
                        m.set_active(!on, cx);
                    });
                    // The button's own fill follows the pin: the page draws it again.
                    window.refresh();
                }),
            icon_button("icon-button-copy", Icon::Copy, "Copy link")
                .moment(copy)
                .focusable(&next(&mut stops, cx))
                .on_click(move |_, _, cx| copy_target.update(cx, |m, cx| m.copied(cx))),
        ];
        let send = [
            IconButton::send("icon-button-send", "Send").focusable(&next(&mut stops, cx)),
            IconButton::send("icon-button-send-disabled", "Send").disabled(true),
        ];
        div()
            .flex()
            .flex_col()
            .gap(t.space.s6)
            .child(row("Rest, hover, pressed, focus, disabled", states, t))
            .child(row("Header, composer tool, toolbar tool", sizes, t))
            .child(row("Toggle, off and on", toggles, t))
            .child(row("With a moment: pin, copy", moving, t))
            .child(row("Send, and send with nothing to send", send, t))
            .into_any_element()
    }
}
