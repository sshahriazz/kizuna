//! The avatar button (docs/04 §9.7 "Avatar button"): a button the shape of its avatar, its
//! corner the avatar's plus the gutter (concentric corners, §4), with `space-1` of gutter round
//! the avatar, so the focus ring (drawn inside) sits in the gutter, never on the picture. Hover
//! lays `bg-hover` on the gutter, pressed `bg-pressed`; the presence ring follows. Named by the
//! person and their presence ("Mei Chen, online"), or by what it does.

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::{AvatarSize, Ground, Person, Presence, avatar};
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Layers, Paint, Popup, Press, picture};
use crate::traits::{Clickable, Disableable};
use crate::{ActiveTheme as _, Theme};

/// An avatar that is a button. Build it with [`avatar_button`].
#[derive(IntoElement)]
pub struct AvatarButton {
    id: ElementId,
    person: Person,
    size: AvatarSize,
    presence: Option<Presence>,
    ground: Ground,
    label: Option<SharedString>,
    reason: Option<SharedString>,
    /// Its Tab stop, for its tooltip (the press core keeps the one it tracks).
    focus: Option<FocusHandle>,
    press: Press,
    held: Option<Held>,
}

/// A button showing `person`'s avatar (`size-avatar-32`), with element `id`, named after them.
#[must_use]
pub fn avatar_button(id: impl Into<ElementId>, person: &Person) -> AvatarButton {
    AvatarButton {
        id: id.into(),
        person: person.clone(),
        size: AvatarSize::default(),
        presence: None,
        ground: Ground::default(),
        label: None,
        reason: None,
        focus: None,
        press: Press::default(),
        held: None,
    }
}

impl AvatarButton {
    #[must_use]
    pub const fn avatar_size(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// With `presence`'s mark, and its word in the name.
    #[must_use]
    pub const fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// The surface it sits on (the gutter at rest, and the presence ring).
    #[must_use]
    pub const fn on(mut self, ground: Ground) -> Self {
        self.ground = ground;
        self
    }

    /// Named by what it does ("Your account") instead of the person's name.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A Tab stop through `focus`.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self.focus = Some(focus.clone());
        self
    }

    /// Why it is disabled, when a missing server part is the reason ("Your presence and
    /// status are coming soon."): while disabled, a tooltip says its name and why, and screen
    /// readers hear it as its description (§10.3).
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

    /// It opens `popup` (your account's menu): screen readers hear it collapsed, or expanded
    /// while the popup is open ([`AvatarButton::expanded`]).
    #[must_use]
    pub fn popup(mut self, popup: Popup) -> Self {
        self.press = self.press.popup(popup);
        self
    }

    /// Its popup ([`AvatarButton::popup`]) is open.
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.press = self.press.expanded(expanded);
        self
    }

    /// Its accessible name: the label, or the person's name, then the presence's word.
    fn name(&self) -> SharedString {
        let base = self.label.as_ref().unwrap_or_else(|| self.person.name());
        match self.presence {
            Some(presence) => format!("{base}, {}", presence.spoken()).into(),
            None => base.clone(),
        }
    }
}

impl Disableable for AvatarButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for AvatarButton {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

/// The gutter's layers: clear at rest, `bg-hover` under the pointer, `bg-pressed` pressed.
fn layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        hover: Paint::CLEAR.fill(c.bg_hover),
        pressed: Paint::CLEAR.fill(c.bg_pressed),
        ..Layers::default()
    }
}

impl RenderOnce for AvatarButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = std::sync::Arc::clone(cx.theme());
        let side = self.size.of(&theme);
        let gutter = theme.space.s1;
        let layers = layers(&theme);
        let name = self.name();
        let mut face = avatar("avatar", &self.person)
            .avatar_size(self.size)
            .on(self.ground)
            .decorative();
        // A still picture of hover or pressed can't recolour the ring, so it shows none.
        let still_layer = matches!(self.held, Some(Held::Hover | Held::Pressed));
        if let Some(presence) = self.presence.filter(|_| !still_layer) {
            face = face.presence(presence);
        }
        let el = div()
            .id(self.id.clone())
            .flex()
            .flex_none()
            .p(gutter)
            .rounded(theme.corner.avatar.radius(side) + gutter);
        match self.held {
            Some(held) => {
                let off = self.press.is_disabled();
                let (el, _) = picture(el, &name, &layers, held, off, &theme);
                el.child(face).into_any_element()
            }
            None => {
                let el = el
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .child(face.in_row());
                let reason = self.reason.filter(|_| self.press.is_disabled());
                let Some(reason) = reason else {
                    return self.press.wire(el, &layers, window, cx).into_any_element();
                };
                let el = self
                    .press
                    .wire(el.aria_description(reason.clone()), &layers, window, cx);
                let says = tip(name).reason(reason);
                tooltip(el, &self.id, self.focus.as_ref(), says, window, cx).into_any_element()
            }
        }
    }
}
