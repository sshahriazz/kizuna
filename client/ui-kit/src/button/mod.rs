//! Buttons and icon buttons (docs/04 §9.1, §10.3).
//!
//! A **button** ([`button`]) is a box `size-control` (Default) or `size-control-sm` (Small) tall,
//! padded `space-button-x` (or `space-3`) at the sides, `radius-button`, with a `line-edge`
//! edge in every style so a style change never changes its size. Its label is `body` at its
//! button weight and never truncates or wraps: the button sizes to it. An optional icon
//! (`size-icon-md`, `space-2` from the label) sits before or after it in the label's colour.
//! Five styles ([`ButtonStyle`]): primary, secondary, soft, ghost and danger.
//!
//! - **Toggle button** (`aria-pressed`): a ghost or secondary button; on, `bg-selected` with
//!   `accent-text`.
//! - **Joined buttons** ([`joined`]) share their inner edges and round only their outer
//!   corners.
//! - **Loading** ([`Button::loading`]): the label stays laid out but invisible, so the width
//!   holds; the button is busy (announced), keeps focus and hover, ignores presses at once, and
//!   shows `loader` in the label's colour only after `delay-pending`.
//! - **Menu button** ([`Button::popup`]): heard collapsed, or expanded while its menu or list
//!   box is open ([`Button::expanded`]).
//! - **No movement**: pressing flattens the shadow and deepens the fill; nothing sinks.
//! - **Tooltip** (docs/04 §9.9): a button with a shortcut shows its keys as key caps, and a
//!   disabled one with a [`Button::reason`] says why on a second line.
//!
//! An **icon button** ([`icon_button`]) is square with no fill or edge at rest; the send button
//! is the one filled icon button ([`IconButton::send`]). Every state comes from the press core
//! (§10): hover and press are instant, the focus ring shows for keyboard focus only.

mod icon_button;
mod joined;
mod members;
mod pending;
pub(crate) mod preview;
pub(crate) mod style;

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

pub use icon_button::{IconButton, IconButtonSize, icon_button};
pub use joined::{Joint, joined};
pub use members::{MembersButton, members_button};
pub use style::ButtonStyle;
/// A button style's press-core layers, for kit parts drawn as a button with content of their own
/// (the jump pill's number cross-fades, docs/04 §7.3 row 33).
pub(crate) use style::layers as style_layers;

/// What a button opens ([`Button::popup`], [`IconButton::popup`]).
pub use crate::press::Popup;

use crate::icon::{Icon, IconColor, IconMoment, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::motion::loops;
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Press, follow, picture};
use crate::shortcuts;
use crate::traits::{Clickable, Disableable, Sizable, Size, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// Which side of the label an icon sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

/// A button. Build it with [`button`].
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    style: ButtonStyle,
    size: Size,
    icon: Option<(Icon, Side)>,
    moment: Option<Entity<IconMoment>>,
    shortcut: Option<&'static str>,
    joint: Joint,
    press: Press,
    held: Option<Held>,
    /// Its Tab stop, for its tooltip (the press core keeps the one it tracks).
    focus: Option<FocusHandle>,
    reason: Option<SharedString>,
    on_tone: bool,
    /// A ghost button that removes something: its label `danger-text`.
    destructive: bool,
    /// What screen readers hear in place of the label ([`Button::accessible_name`]).
    spoken: Option<SharedString>,
}

/// A secondary button labelled `label` (sentence case, naming the action: "Send invite"), with
/// element `id`. Give it a Tab stop with [`Button::focusable`] and its action with
/// [`Clickable::on_click`].
#[must_use]
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        style: ButtonStyle::default(),
        size: Size::Default,
        icon: None,
        moment: None,
        shortcut: None,
        joint: Joint::Alone,
        press: Press::default(),
        held: None,
        focus: None,
        reason: None,
        on_tone: false,
        destructive: false,
        spoken: None,
    }
}

impl Button {
    /// What screen readers hear in place of the label, for a label that doesn't say it alone
    /// (an emoji: "Emoji: 🎧", the status editor's emoji button).
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.spoken = Some(name.into());
        self
    }

    /// Drawn in `style` (secondary by default).
    #[must_use]
    pub const fn variant(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// `icon` before the label.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some((icon, Side::Before));
        self
    }

    /// `icon` after the label (a menu's chevron, an external link).
    #[must_use]
    pub const fn icon_after(mut self, icon: Icon) -> Self {
        self.icon = Some((icon, Side::After));
        self
    }

    /// Draws `moment`'s view before the label instead of a still icon, so its §8.6 moment
    /// plays here (the copy field's `copy`, which swaps to a check). Make the moment at
    /// `size-icon-md`; the button keeps its colours in step with its look.
    #[must_use]
    pub fn moment(mut self, moment: Entity<IconMoment>) -> Self {
        self.moment = Some(moment);
        self
    }

    /// A Tab stop through `focus`, showing the ring while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// Its action is on its way: busy (announced), the label hidden with its width kept, the
    /// spinner after `delay-pending`; presses are ignored, focus and hover stay.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.press = self.press.busy(loading);
        self
    }

    /// The shortcut that does the same, by its id in the shortcut registry: screen readers
    /// hear its keys (`aria-keyshortcuts`), and its tooltip shows them as key caps.
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
        self
    }

    /// Why it is disabled ("Only admins can invite people."), when permissions or a missing
    /// server part are the reason (docs/04 §10.3): while disabled, its tooltip says it on a
    /// second line and screen readers hear it as its description.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// A ghost button whose action takes something away and can be done again ("Remove link"
    /// in the link dialog, docs/04 §9.3): its label `danger-text` at rest, under the pointer and
    /// pressed. Only for the ghost style; a destructive action that can't be undone confirms
    /// with a danger button instead.
    #[must_use]
    pub const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Drawn on a status fill (a toast's, a banner's): a soft button keeps its hover fill
    /// while pressed (docs/04 §10.3).
    #[must_use]
    pub const fn on_tone(mut self, on_tone: bool) -> Self {
        self.on_tone = on_tone;
        self
    }

    /// Its place in a row of [`joined`] buttons (set by [`joined`]).
    #[must_use]
    pub const fn joint(mut self, joint: Joint) -> Self {
        self.joint = joint;
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// It opens `popup` (a menu button): screen readers hear it collapsed, or expanded while
    /// the popup is open ([`Button::expanded`]).
    #[must_use]
    pub fn popup(mut self, popup: Popup) -> Self {
        self.press = self.press.popup(popup);
        self
    }

    /// Its popup ([`Button::popup`]) is open.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.press = self.press.expanded(expanded);
        self
    }
}

impl Disableable for Button {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Button {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Toggleable for Button {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Sizable for Button {
    fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

/// The side padding at `size`: `space-button-x`, or `space-3` when small.
const fn pad_x(size: Size, theme: &Theme) -> gpui::Pixels {
    match size {
        Size::Default => theme.space.button_x,
        Size::Small => theme.space.s3,
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let on = self.press.toggled() != ToggleState::Off;
        let layers = if self.destructive && self.style == ButtonStyle::Ghost {
            style::destructive_ghost(&theme)
        } else if self.on_tone {
            style::on_tone(self.style, on, &theme)
        } else {
            style::layers(self.style, on, &theme)
        };
        let busy = self.press.is_busy() && self.held.is_none();
        let spinner = busy && pending::spinner_due(&self.id, window, cx);
        let id = self.id.clone();
        let selector = self.id.clone();
        let spinner_selector = format!("{}-spinner", self.id);
        let el = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(self.size.control_height(&theme))
            .px(pad_x(self.size, &theme))
            .border(theme.line.edge)
            .type_style(&theme.text.body_button)
            .whitespace_nowrap();
        let el = self.joint.corners(el, theme.radius.button, &theme);
        let inherited = window.text_style().color;
        let (el, looks) = match self.held {
            Some(held) => {
                let disabled = self.press.is_disabled();
                let (el, look) = picture(el, &self.label, &layers, held, disabled, &theme);
                let still = crate::press::Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, still)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                let name = self.spoken.clone().unwrap_or_else(|| self.label.clone());
                (el.role(Role::Button).aria_label(name), looks)
            }
        };
        let icon = |icon: Icon| {
            follow(
                glyph(
                    icon,
                    false,
                    IconSize::Md.of(&theme),
                    inherited,
                    Pose::REST,
                    &theme,
                ),
                &looks,
                inherited,
            )
        };
        let (before, after): (Option<AnyElement>, Option<AnyElement>) = match self.icon {
            Some((i, Side::Before)) => (Some(icon(i).into_any_element()), None),
            Some((i, Side::After)) => (None, Some(icon(i).into_any_element())),
            None => (None, None),
        };
        let before = match &self.moment {
            Some(moment) => {
                let off = self.press.is_disabled();
                let destructive = self.destructive && self.style == ButtonStyle::Ghost;
                let (rest, hover) = if destructive && !off {
                    // Its icon is its label's colour throughout (style::destructive_ghost).
                    (IconColor::Danger, None)
                } else {
                    self.style.icon_colors(on, off)
                };
                // A held picture shows the state's colour; a live button lets the group hover.
                let (rest, hover) = match self.held {
                    Some(Held::Hover | Held::Pressed) => (hover.unwrap_or(rest), None),
                    _ => (rest, hover),
                };
                moment.update(cx, |m, cx| {
                    m.set_color(rest, cx);
                    m.set_hover(hover, cx);
                });
                Some(moment.clone().into_any_element())
            }
            None => before,
        };
        let content = div()
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .when(busy, |c| c.invisible())
            .children(before)
            .child(self.label.clone())
            .children(after);
        let el = el.child(content).when(spinner, |el| {
            let loader = loops::spinner(icon(Icon::Loader), cx);
            el.child(
                div()
                    .debug_selector(move || spinner_selector)
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(loader),
            )
        });
        if self.held.is_some() {
            return el.into_any_element();
        }
        let el = match self.shortcut.and_then(|id| shortcuts::aria_keys(cx, id)) {
            Some(keys) => el.aria_keyshortcuts(keys),
            None => el,
        };
        let disabled = self.press.is_disabled();
        let reason = self.reason.filter(|_| disabled);
        let el = match &reason {
            Some(reason) => el.aria_description(reason.clone()),
            None => el,
        };
        let el = self.press.wire(el, &layers, window, cx);
        // A labelled button's tooltip only adds its keys or why it is disabled.
        if self.shortcut.is_none() && reason.is_none() {
            return el.into_any_element();
        }
        let mut says = tip(self.label);
        if let Some(shortcut) = self.shortcut {
            says = says.shortcut(shortcut);
        }
        if let Some(reason) = reason {
            says = says.reason(reason);
        }
        tooltip(el, &id, self.focus.as_ref(), says, window, cx).into_any_element()
    }
}
