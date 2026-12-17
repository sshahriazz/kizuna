//! The icon button (docs/04 §9.1 "Icon button"): a square with no fill or edge at rest, its icon
//! `text-secondary` at rest and `text-primary` under the pointer (§8.3), `radius-icon-button`.
//! Its name is what it does; its tooltip (docs/04 §9.9) shows that name and its shortcut as
//! key caps (and, disabled, why: [`IconButton::reason`]), and screen readers hear the keys
//! (`aria-keyshortcuts`).
//!
//! - **Toggle on** (the open pane's button, pinned, saved): `bg-selected`, the icon
//!   `accent-text`, in the fill weight where the icon has one (`pin`, `bookmark`).
//! - **Send** ([`IconButton::send`]) is the one filled icon button: a primary button at
//!   `size-send`, `radius-send`, `send` at `size-icon-send`, `shadow-button`.
//! - **A moving icon** ([`IconButton::moment`]): the §8.6 moments (send, bell, copy, pin,
//!   bookmark) play in the caller's [`IconMoment`] view, which the button keeps in its colours.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::style::{primary, quiet};
use crate::icon::{Icon, IconColor, IconMoment, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Layers, Looks, Paint, Press, follow, picture};
use crate::shortcuts;
use crate::traits::{Clickable, Disableable, Sizable, Size, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme};

/// An icon button's box (docs/04 §9.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum IconButtonSize {
    /// Headers, panes, toasts, dialogs: `size-icon-button`, the icon `size-icon-control`.
    #[default]
    Default,
    /// Composer tools: `size-control-sm`, the icon `size-icon-control`.
    Small,
    /// Floating and selection toolbars: `size-tool`, the icon `size-icon-md`.
    Tool,
    /// Inside a row or a section header (a row's actions, a section's `plus`): the icon
    /// `size-icon-sm` in a box the minimum target wide (24 × 24, §4), so a small drawing keeps a
    /// whole target.
    Row,
}

impl IconButtonSize {
    /// The box's side.
    #[must_use]
    pub const fn side(self, theme: &Theme) -> Pixels {
        match self {
            Self::Default => theme.size.icon_button,
            Self::Small => theme.size.control_sm,
            Self::Tool => theme.size.tool,
            Self::Row => theme.size.min_target,
        }
    }

    /// The icon's size token in this box (an [`IconMoment`] for it is made at this size).
    #[must_use]
    pub const fn icon(self) -> IconSize {
        match self {
            Self::Default | Self::Small => IconSize::Control,
            Self::Tool => IconSize::Md,
            Self::Row => IconSize::Sm,
        }
    }
}

/// What the button draws: a still icon, or a moment's view.
enum Glyph {
    Still(Icon),
    Moment(Entity<IconMoment>),
}

/// An icon button. Build it with [`icon_button`] or [`IconButton::send`].
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    label: SharedString,
    glyph: Glyph,
    size: IconButtonSize,
    send: bool,
    muted: bool,
    /// On a code block: `code-muted`, `code-text` under the pointer.
    on_code: bool,
    shortcut: Option<&'static str>,
    press: Press,
    held: Option<Held>,
    /// Its Tab stop, for its tooltip (the press core keeps the one it tracks).
    focus: Option<FocusHandle>,
    reason: Option<SharedString>,
}

/// An icon button showing `icon`, named `label` for screen readers and its tooltip ("Members",
/// "Close"), with element `id`.
#[must_use]
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
) -> IconButton {
    IconButton {
        id: id.into(),
        label: label.into(),
        glyph: Glyph::Still(icon),
        size: IconButtonSize::Default,
        send: false,
        muted: false,
        on_code: false,
        shortcut: None,
        press: Press::default(),
        held: None,
        focus: None,
        reason: None,
    }
}

impl IconButton {
    /// The composer's send button, named `label` ("Send").
    #[must_use]
    pub fn send(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            send: true,
            ..icon_button(id, Icon::Send, label)
        }
    }

    /// Its box (headers by default; [`Sizable`] picks Default or Small).
    #[must_use]
    pub const fn box_size(mut self, size: IconButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Draws `moment`'s view instead of a still icon, so its §8.6 moment plays here. Make the
    /// moment at [`IconButtonSize::icon`]'s size; the button keeps its colours in step.
    #[must_use]
    pub fn moment(mut self, moment: Entity<IconMoment>) -> Self {
        self.glyph = Glyph::Moment(moment);
        self
    }

    /// The icon `text-muted` at rest, as a toolbar's tools are (§9.1).
    #[must_use]
    pub const fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// On a code block (its copy button, §9.6): the icon `code-muted` at rest and `code-text`
    /// on `bg-hover` under the pointer, the pairs the code colours promise.
    #[must_use]
    pub const fn on_code(mut self, on_code: bool) -> Self {
        self.on_code = on_code;
        self
    }

    /// A Tab stop through `focus` (a toolbar gives its roving handle).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// It opens `popup` (a message's "More" menu): screen readers hear it collapsed, or
    /// expanded while the popup is open ([`IconButton::expanded`]).
    #[must_use]
    pub fn popup(mut self, popup: super::Popup) -> Self {
        self.press = self.press.popup(popup);
        self
    }

    /// Its popup ([`IconButton::popup`]) is open.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.press = self.press.expanded(expanded);
        self
    }

    /// Stays reachable by its toolbar's arrow keys while disabled, so it can be read, but does
    /// nothing (as in menus and tabs, §10.3).
    #[must_use]
    pub(crate) fn reachable_when_disabled(mut self) -> Self {
        self.press = self.press.focusable_when_disabled(true);
        self
    }

    /// Its action is on its way: busy, presses ignored, focus and hover kept.
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.press = self.press.busy(loading);
        self
    }

    /// The shortcut that does the same, by its id in the shortcut registry.
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
        self
    }

    /// Why it is disabled, when permissions or a missing server part are the reason: while
    /// disabled, its tooltip says it on a second line and screen readers hear it as its
    /// description (docs/04 §10.3).
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// Its name.
    #[must_use]
    pub const fn label(&self) -> &SharedString {
        &self.label
    }

    /// The colour tokens its icon takes at rest and under the pointer; they are its layers'
    /// content colours (a test holds them together).
    fn colours(&self, on: bool) -> (IconColor, Option<IconColor>) {
        if self.press.is_disabled() {
            (IconColor::Disabled, None)
        } else if self.send {
            (IconColor::OnAccent, None)
        } else if on {
            (IconColor::Accent, Some(IconColor::Primary))
        } else if self.on_code {
            (IconColor::CodeMuted, Some(IconColor::CodeText))
        } else if self.muted {
            (IconColor::Muted, Some(IconColor::Primary))
        } else {
            (IconColor::Secondary, Some(IconColor::Primary))
        }
    }
}

/// The layers of an icon button: the send button's are primary's; the rest are quiet, their
/// icon `text-secondary` (or `text-muted` in a toolbar) at rest.
fn layers(send: bool, muted: bool, on: bool, theme: &Theme) -> Layers {
    if send {
        return primary(theme);
    }
    let rest = if muted {
        theme.colors.text_muted
    } else {
        theme.colors.text_secondary
    };
    quiet(rest, on, theme)
}

/// The layers of an icon button on a code block: `code-muted`, then `code-text` on `bg-hover`
/// under the pointer and on `bg-pressed` pressed (the pairs `code-bg`'s checks cover).
fn code_layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR.content(c.code_muted),
        value: Paint::CLEAR,
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.code_text),
        pressed: Paint::CLEAR.fill(c.bg_pressed).content(c.code_text),
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

impl Disableable for IconButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for IconButton {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Toggleable for IconButton {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Sizable for IconButton {
    fn size(mut self, size: Size) -> Self {
        self.size = match size {
            Size::Default => IconButtonSize::Default,
            Size::Small => IconButtonSize::Small,
        };
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let on = self.press.toggled() != ToggleState::Off;
        let layers = if self.on_code {
            code_layers(&theme)
        } else {
            layers(self.send, self.muted, on, &theme)
        };
        let (side, radius, icon_size) = if self.send {
            (theme.size.send, theme.radius.send, IconSize::Send)
        } else {
            (
                self.size.side(&theme),
                theme.radius.icon_button,
                self.size.icon(),
            )
        };
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(side)
            .rounded(radius)
            // The send button has `line-edge` like every filled button, so it never resizes.
            .when(self.send, |el| el.border(theme.line.edge));
        let (el, looks) = match self.held {
            Some(held) => {
                let off = self.press.is_disabled();
                let (el, look) = picture(el, &self.label, &layers, held, off, &theme);
                let looks = Looks {
                    rest: look,
                    hover: None,
                    pressed: None,
                    focus: None,
                };
                (el, looks)
            }
            None => {
                let looks = layers.resolve(self.press.status(window, cx), &theme);
                (el.role(Role::Button).aria_label(self.label.clone()), looks)
            }
        };
        let (rest, hover) = self.colours(on);
        let content: AnyElement = match &self.glyph {
            Glyph::Still(icon) => {
                let inherited = rest.of(&theme);
                let size = icon_size.of(&theme);
                let svg = glyph(*icon, on, size, inherited, Pose::REST, &theme);
                follow(svg, &looks, inherited).into_any_element()
            }
            Glyph::Moment(moment) => {
                // A held picture shows the state's colour; a live button lets the group hover.
                let (rest, hover) = match self.held {
                    Some(Held::Hover | Held::Pressed) => (hover.unwrap_or(rest), None),
                    _ => (rest, hover),
                };
                moment.update(cx, |m, cx| {
                    m.set_color(rest, cx);
                    m.set_hover(hover, cx);
                });
                moment.clone().into_any_element()
            }
        };
        let el = el.child(content);
        if self.held.is_some() {
            return el.into_any_element();
        }
        let el = match self.shortcut.and_then(|id| shortcuts::aria_keys(cx, id)) {
            Some(keys) => el.aria_keyshortcuts(keys),
            None => el,
        };
        let reason = self.reason.filter(|_| self.press.is_disabled());
        let el = match &reason {
            Some(reason) => el.aria_description(reason.clone()),
            None => el,
        };
        let el = self.press.wire(el, &layers, window, cx);
        // Every icon-only button has a tooltip: its name, its keys, and why it is disabled.
        let mut says = tip(self.label);
        if let Some(shortcut) = self.shortcut {
            says = says.shortcut(shortcut);
        }
        if let Some(reason) = reason {
            says = says.reason(reason);
        }
        tooltip(el, &self.id, self.focus.as_ref(), says, window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn the_icons_colour_tokens_are_its_layers_content() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                for (send, muted, on, disabled) in [
                    (false, false, false, false),
                    (false, true, false, false),
                    (false, false, true, false),
                    (true, false, false, false),
                    (false, false, false, true),
                    (true, false, false, true),
                ] {
                    let button = IconButton {
                        send,
                        muted,
                        ..icon_button("b", Icon::Pin, "Pin")
                    }
                    .disabled(disabled);
                    let status = if disabled {
                        Status::Disabled
                    } else {
                        Status::Ready
                    };
                    let looks = layers(send, muted, on, &theme).resolve(status, &theme);
                    let (rest, hover) = button.colours(on);
                    let at = format!("send {send}, muted {muted}, on {on}, disabled {disabled}");
                    assert_eq!(looks.rest.content, Some(rest.of(&theme)), "{at}");
                    let hovered = looks.hover.and_then(|l| l.content);
                    match hover {
                        Some(hover) => assert_eq!(hovered, Some(hover.of(&theme)), "{at}"),
                        None => assert!(hovered.is_none_or(|c| c == rest.of(&theme)), "{at}"),
                    }
                }
            }
        }
    }

    #[test]
    fn every_box_is_a_full_target() {
        for identity in Identity::ALL {
            for density in Density::ALL {
                let theme = Theme::new(identity, Variant::Light, density, 1.0);
                for size in [
                    IconButtonSize::Default,
                    IconButtonSize::Small,
                    IconButtonSize::Tool,
                    IconButtonSize::Row,
                ] {
                    assert!(size.side(&theme) >= theme.size.min_target, "{size:?}");
                }
                assert!(theme.size.send >= theme.size.min_target);
            }
        }
    }
}
