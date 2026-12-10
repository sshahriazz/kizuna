//! The field trigger (docs/04 §9.3 *Field trigger*): a button drawn as a field, which opens the
//! real one (the search overlay, the quick switcher). `bg-sunken`, a `border-subtle` edge at
//! `line-edge`, `radius-sm`, padded `space-2-5`; `search` at `size-icon-md` in `text-muted`,
//! `space-2` before the placeholder in `label`, `text-muted`. Its height is the place's
//! ([`TriggerPlace`]). Hover turns the edge `border-strong` (§10.3); pressed shows nothing
//! more; keyboard focus draws the ring with a `focus-ring` edge.
//!
//! Its shortcut ([`FieldTrigger::shortcut`]) is heard (`aria-keyshortcuts`) and shown at its end
//! as key caps ("⌘F", 9.7).

use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Held, Layers, Looks, Paint, Press, follow, picture};
use crate::shortcuts;
use crate::traits::{Clickable, Disableable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// Where a field trigger sits, which sets its height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TriggerPlace {
    /// In a page: `size-control`.
    #[default]
    Page,
    /// In the sidebar: `size-row-nav`.
    Sidebar,
    /// In the title bar, centred, up to `size-field-max` wide: `size-control-sm`.
    TitleBar,
}

impl TriggerPlace {
    /// Its height in `theme`.
    #[must_use]
    pub const fn height(self, theme: &Theme) -> Pixels {
        match self {
            Self::Page => theme.size.control,
            Self::Sidebar => theme.size.row_nav,
            Self::TitleBar => theme.size.control_sm,
        }
    }
}

/// A button drawn as a field. Build it with [`field_trigger`].
#[derive(IntoElement)]
pub struct FieldTrigger {
    id: ElementId,
    label: SharedString,
    placeholder: Option<SharedString>,
    place: TriggerPlace,
    shortcut: Option<&'static str>,
    press: Press,
    held: Option<Held>,
}

/// A field trigger named `label` ("Search"), with element `id`; its placeholder is the label
/// unless [`FieldTrigger::placeholder`] says otherwise.
#[must_use]
pub fn field_trigger(id: impl Into<ElementId>, label: impl Into<SharedString>) -> FieldTrigger {
    FieldTrigger {
        id: id.into(),
        label: label.into(),
        placeholder: None,
        place: TriggerPlace::Page,
        shortcut: None,
        press: Press::default(),
        held: None,
    }
}

impl FieldTrigger {
    /// The words shown ("Search Kizuna Core"); the name stays the label.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Where it sits (a page by default).
    #[must_use]
    pub const fn place(mut self, place: TriggerPlace) -> Self {
        self.place = place;
        self
    }

    /// The shortcut that opens the same, by its id in the shortcut registry.
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
        self
    }

    /// A Tab stop through `focus`.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for FieldTrigger {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for FieldTrigger {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

/// A trigger's layers (§10.3, *Field triggers*): the field's sunken look with a subtle edge and
/// muted content; hover turns the edge `border-strong`, which pressed keeps; disabled mutes the
/// content to `text-disabled`.
fn layers(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_sunken)
            .edge(c.border_subtle)
            .content(c.text_muted),
        value: Paint::CLEAR,
        hover: Paint::CLEAR.edge(c.border_strong),
        pressed: Paint::CLEAR,
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

impl RenderOnce for FieldTrigger {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let layers = layers(&theme);
        let selector = self.id.clone();
        let el = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .h(self.place.height(&theme))
            .px(theme.space.s2_5)
            .min_w_0()
            .when(self.place == TriggerPlace::TitleBar, |d| {
                d.w_full().max_w(theme.size.field_max)
            })
            .rounded(theme.radius.sm)
            .border(theme.line.edge)
            .type_style(&theme.text.label);
        let (el, looks) = match self.held {
            Some(held) => {
                let off = self.press.is_disabled();
                let (el, look) = picture(el, &self.label, &layers, held, off, &theme);
                let still = Looks {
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
        let inherited = window.text_style().color;
        let size = IconSize::Md.of(&theme);
        let search = glyph(Icon::Search, false, size, inherited, Pose::REST, &theme);
        let el = el.child(follow(search, &looks, inherited)).child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(self.placeholder.unwrap_or_else(|| self.label.clone())),
        );
        let caps = self.shortcut.map(|id| shortcuts::key_caps(cx, id));
        let el = el.children(caps.unwrap_or_default());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn hover_strengthens_the_edge_and_nothing_else_moves() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                let c = &theme.colors;
                let looks = layers(&theme).resolve(Status::Ready, &theme);
                assert_eq!(looks.rest.fill, Some(c.bg_sunken));
                assert_eq!(looks.rest.edge, Some(c.border_subtle));
                let hover = looks.hover.unwrap_or_default();
                assert_eq!(hover.edge, Some(c.border_strong));
                assert_eq!(hover.fill, Some(c.bg_sunken), "no state layer");
                let pressed = looks.pressed.unwrap_or_default();
                assert_eq!(pressed.edge, Some(c.border_strong), "pressed keeps hover's");
                assert_eq!(pressed.fill, Some(c.bg_sunken));
                assert_eq!(looks.focus.and_then(|l| l.edge), Some(c.focus_ring));
                let off = layers(&theme).resolve(Status::Disabled, &theme);
                assert_eq!(off.rest.content, Some(c.text_disabled));
                assert_eq!(off.rest.edge, Some(c.border_subtle));
            }
        }
    }
}
