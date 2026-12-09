//! The press core's specimen: a labelled plate built the way every kit component is (design
//! rule 4), taking every shared state. It is no screen's control. The Gallery's Foundation page
//! shows the core's states with it, and the Gallery's own switches use it until the kit's
//! buttons and segmented control arrive (K12, K13).
//!
//! A transient state (hover, pressed, keyboard focus) can also be [`Held`] still: the plate is
//! then a picture of that state, painted from the same resolved [`Looks`](super::Looks), and
//! takes no input.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Refineable as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{Layers, Paint, Press, Shadow, Status, wire};
use crate::registry::{self, Component, Scope};
use crate::traits::{Clickable, Disableable, Selectable, Sizable, Size, ToggleState, Toggleable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A transient state shown still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Held {
    /// The pointer over it.
    Hover,
    /// The pointer (or Space or Enter) down on it.
    Pressed,
    /// Keyboard focus: the focus ring.
    Focus,
}

impl Held {
    pub const ALL: [Self; 3] = [Self::Hover, Self::Pressed, Self::Focus];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hover => "Hover",
            Self::Pressed => "Pressed",
            Self::Focus => "Focus",
        }
    }
}

/// A labelled pressable plate: rest, hover, pressed, focus, disabled, busy, selected and
/// toggled (on or mixed), at either [`Size`].
#[derive(IntoElement)]
pub struct Specimen {
    id: ElementId,
    label: SharedString,
    size: Size,
    press: Press,
    held: Option<Held>,
}

impl Specimen {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: Size::Default,
            press: Press::default(),
            held: None,
        }
    }

    /// A Tab stop through `focus`, showing the ring while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.press = self.press.focusable(focus);
        self
    }

    /// Its action is on its way: hover and focus show, presses don't.
    #[must_use]
    pub fn busy(mut self, busy: bool) -> Self {
        self.press = self.press.busy(busy);
        self
    }

    /// Shows `held` still, as a picture that takes no input.
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for Specimen {
    fn disabled(mut self, disabled: bool) -> Self {
        self.press = self.press.disabled(disabled);
        self
    }
}

impl Clickable for Specimen {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.press = self.press.on_click(handler);
        self
    }
}

impl Selectable for Specimen {
    fn selected(mut self, selected: bool) -> Self {
        self.press = self.press.selected(selected);
        self
    }
}

impl Toggleable for Specimen {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.press = self.press.toggle_state(state);
        self
    }
}

impl Sizable for Specimen {
    fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

/// The plate's layers: a raised plate with the button shadow; on (selected, toggled on or
/// mixed) takes the selected fill.
fn layers(theme: &Theme, on: bool) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(c.border_edge)
            .content(c.text_secondary)
            .shadow(Shadow::Button),
        value: if on {
            Paint::CLEAR.fill(c.bg_selected).content(c.text_primary)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
        pressed: Paint::CLEAR
            .fill(c.bg_pressed)
            .content(c.text_primary)
            .shadow(Shadow::Pressed),
        disabled: Paint::CLEAR
            .edge(c.border_subtle)
            .content(c.text_disabled)
            .shadow(Shadow::None),
    }
}

impl RenderOnce for Specimen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let on = self.press.toggled() != ToggleState::Off || self.press.is_selected();
        let layers = layers(&theme, on);
        let selector = self.id.clone();
        let el = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(self.size.control_height(&theme))
            .px(theme.space.button_x)
            .rounded(theme.radius.button)
            .border(theme.line.edge)
            .type_style(&theme.text.label)
            .child(self.label.clone());
        let Some(held) = self.held else {
            let el = el.role(Role::Button).aria_label(self.label);
            return self.press.wire(el, &layers, window, cx).into_any_element();
        };
        let status = if self.press.is_disabled() {
            Status::Disabled
        } else {
            Status::Ready
        };
        let looks = layers.resolve(status, &theme);
        let look = match held {
            Held::Hover => looks.hover,
            Held::Pressed => looks.pressed,
            Held::Focus => looks.focus,
        }
        .unwrap_or(looks.rest);
        let mut el = el
            .role(Role::Image)
            .aria_label(format!("{}, {}", self.label, held.name()));
        el.style().refine(&wire::rest_style(&look, &theme));
        el.into_any_element()
    }
}

/// The states the preview shows, in order: live ones, and transient ones held still.
#[derive(Clone, Copy)]
enum Shown {
    Rest,
    Held(Held),
    Disabled,
    Busy,
    Selected,
    Toggled(ToggleState),
}

const SHOWN: [(Shown, &str); 9] = [
    (Shown::Rest, "Rest"),
    (Shown::Held(Held::Hover), "Hover"),
    (Shown::Held(Held::Pressed), "Pressed"),
    (Shown::Held(Held::Focus), "Focus"),
    (Shown::Disabled, "Disabled"),
    (Shown::Busy, "Busy"),
    (Shown::Selected, "Selected"),
    (Shown::Toggled(ToggleState::On), "On"),
    (Shown::Toggled(ToggleState::Indeterminate), "Mixed"),
];

const SIZES: [(Size, &str); 2] = [(Size::Default, "Default"), (Size::Small, "Small")];

impl Component for Specimen {
    const NAME: &'static str = "Press specimen";
    const SCOPE: Scope = Scope::Foundation;
    const STATUS: registry::Status = registry::Status::Fixture;
    const DESCRIPTION: &'static str = "A labelled plate on the press core, in every state the \
        components share (docs/04 §10), at both sizes. No screen uses it: it shows the \
        foundation every component is built on.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let focus = window.use_keyed_state("press-specimen-focus", cx, |_, cx| {
            (0..SHOWN.len() * SIZES.len())
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect::<Vec<FocusHandle>>()
        });
        let focus = focus.read(cx).clone();
        let theme = Arc::clone(cx.theme());
        let rows = SIZES.iter().enumerate().map(|(row, (size, size_name))| {
            let plates = SHOWN.iter().enumerate().map(|(i, (shown, name))| {
                let id = SharedString::from(format!("specimen-{size_name}-{name}"));
                let plate = Specimen::new(id, *name)
                    .size(*size)
                    .focusable(&focus[row * SHOWN.len() + i]);
                match *shown {
                    Shown::Rest => plate,
                    Shown::Held(held) => plate.held(held),
                    Shown::Disabled => plate.disabled(true),
                    Shown::Busy => plate.busy(true),
                    Shown::Selected => plate.selected(true),
                    Shown::Toggled(state) => plate.toggle_state(state),
                }
            });
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s2)
                .child(
                    div()
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.text_muted)
                        .child(*size_name),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(theme.space.s3)
                        .children(plates),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .children(rows)
            .into_any_element()
    }
}
