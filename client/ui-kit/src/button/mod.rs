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
//!
//! An **icon button** ([`icon_button`]) is square with no fill or edge at rest; the send button
//! is the one filled icon button ([`IconButton::send`]). Every state comes from the press core
//! (§10): hover and press are instant, the focus ring shows for keyboard focus only.

mod icon_button;
mod joined;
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
pub use style::ButtonStyle;
/// A button style's press-core layers, for kit parts drawn as a button with content of their own
/// (the jump pill's number cross-fades, docs/04 §7.3 row 33).
pub(crate) use style::layers as style_layers;

/// What a button opens ([`Button::popup`], [`IconButton::popup`]).
pub use crate::press::Popup;

use crate::icon::{Icon, IconMoment, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::motion::loops;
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
    }
}

impl Button {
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
    /// hear its keys (`aria-keyshortcuts`), and its tooltip shows them (K16).
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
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
        let layers = style::layers(self.style, on, &theme);
        let busy = self.press.is_busy() && self.held.is_none();
        let spinner = busy && pending::spinner_due(&self.id, window, cx);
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
                (el.role(Role::Button).aria_label(self.label.clone()), looks)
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
                let (rest, hover) = self.style.icon_colors(on, off);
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
            .child(self.label)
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
        self.press.wire(el, &layers, window, cx).into_any_element()
    }
}
