//! The select (docs/04 §9.2 "Select", §10.3; WAI-ARIA select-only combobox): a trigger drawn as
//! a secondary button, `size-control` tall, a `border-strong` edge at `line-strong`,
//! `radius-button`, padded `space-3`; its value in `body` (plain weight: it is data),
//! truncating, or its placeholder in `text-muted`; `chevron` at `size-icon-md` in `text-muted`
//! at the end, `space-2` from the value. An error draws its edge `danger-solid`.
//!
//! Screen readers hear a combo box named "Label: value", expanded while its list is open.
//! Enter, Space or a click opens the list at the chosen option; ↓ and ↑ do too, Home and End at
//! the first and last option, and a typed letter at the next option starting with it. The list
//! is a menu of options under the trigger (a list box, [`super::ListBox`]), at least as wide as
//! the trigger; choosing closes it at once and focus is back on the trigger.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, ClickEvent, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::entry::ListOption;
use super::list_box::{ListBoxState, OnPick};
use super::view::Menu;
use crate::button::{ButtonStyle, style};
use crate::focus::{ROVING, typed_letter};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{Kind, Slot, TriggerBounds};
use crate::press::{Held, Layers, Paint, Press, picture};
use crate::shortcuts::actions::{SelectFirst, SelectLast, SelectNext, SelectPrev};
use crate::traits::{Clickable as _, Disableable};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// A select. Build it with [`select`].
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    label: SharedString,
    options: Rc<[ListOption]>,
    value: Option<usize>,
    placeholder: Option<SharedString>,
    on_change: Option<OnPick>,
    error: bool,
    focus: Option<FocusHandle>,
    disabled: bool,
    held: Option<Held>,
}

/// A select named `label` ("Sort", "Clear after"), with element `id`, offering `options`.
#[must_use]
pub fn select(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    options: impl IntoIterator<Item = ListOption>,
) -> Select {
    Select {
        id: id.into(),
        label: label.into(),
        options: options.into_iter().collect(),
        value: None,
        placeholder: None,
        on_change: None,
        error: false,
        focus: None,
        disabled: false,
        held: None,
    }
}

impl Select {
    /// The chosen option, by index.
    #[must_use]
    pub const fn value(mut self, value: Option<usize>) -> Self {
        self.value = value;
        self
    }

    /// What it shows while nothing is chosen ("Choose a language").
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// What choosing an option does, with its index: keep it and draw the select again with
    /// it as [`Select::value`].
    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Its value is wrong: the edge turns `danger-solid` (the form field says why, K14).
    #[must_use]
    pub const fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// A Tab stop through `focus` (read once, as the select first draws); without one it keeps
    /// its own.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Shows `held` still, as a picture that takes no input (the Gallery's previews).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }

    /// What screen readers call it: "Label: value", or its label alone with nothing chosen.
    fn name(&self) -> SharedString {
        match self.value.and_then(|i| self.options.get(i)) {
            Some(option) => format!("{}: {}", self.label, option.label).into(),
            None => self.label.clone(),
        }
    }
}

impl Disableable for Select {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A select's trigger and its open list, kept beside it by its id.
struct SelectState {
    slot: Slot<Menu>,
    bounds: TriggerBounds,
    focus: FocusHandle,
}

/// Where the list opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    Chosen,
    First,
    Last,
}

/// What the open list needs from the select.
#[derive(Clone)]
struct Spec {
    label: SharedString,
    options: Rc<[ListOption]>,
    value: Option<usize>,
    on_change: Option<OnPick>,
}

/// Opens `spec`'s list under the trigger at `start`, then finds `typed` in it.
fn open(
    state: &Entity<SelectState>,
    spec: &Spec,
    start: Start,
    typed: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let spec = spec.clone();
    let view = state.update(cx, |s, cx| {
        if s.slot.is_open() {
            return None;
        }
        let trigger = s.bounds.get();
        let Spec {
            label,
            options,
            value,
            on_change,
        } = spec;
        let on_pick: OnPick = Rc::new(move |index, window, cx| {
            if let Some(on_change) = &on_change {
                on_change(index, window, cx);
            }
        });
        let view = s.slot.open(
            Kind::Menu,
            |s: &mut SelectState| &mut s.slot,
            move |_, cx| {
                let last = options.len().saturating_sub(1);
                let list = cx.new(|cx| {
                    let mut list = ListBoxState::new(options.to_vec(), value, cx);
                    match start {
                        Start::Chosen => {}
                        Start::First => {
                            list.go_to(0);
                        }
                        Start::Last => {
                            list.go_to(last);
                        }
                    }
                    list
                });
                let place = super::below(trigger);
                Menu::list(label, list, place, trigger.size.width, on_pick, cx)
            },
            window,
            cx,
        );
        cx.notify();
        Some(view)
    });
    let (Some(view), Some(letter)) = (view, typed) else {
        return;
    };
    let now = cx.background_executor().now();
    let reset = cx.theme().motion.delay.type_ahead;
    if let Some(list) = view.read(cx).options().cloned() {
        list.update(cx, |list, cx| {
            list.type_ahead(letter, now, reset);
            cx.notify();
        });
    }
}

/// The trigger's layers: a secondary button's, with a `danger-solid` edge on error.
fn layers(error: bool, theme: &Theme) -> Layers {
    let mut layers = style::layers(ButtonStyle::Secondary, false, theme);
    if error {
        layers.value = Paint::CLEAR.edge(theme.colors.danger_solid);
    }
    layers
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "select".into());
        let given = self.focus.clone();
        let state = window.use_keyed_state(key, cx, move |_, cx| {
            let focus = given.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
            SelectState {
                slot: Slot::new(&focus),
                bounds: TriggerBounds::new(),
                focus,
            }
        });
        let (focus, bounds, expanded) = {
            let s = state.read(cx);
            (s.focus.clone(), s.bounds.clone(), s.slot.is_open())
        };
        let layers = layers(self.error, &theme);
        let name = self.name();
        let chosen = self
            .value
            .and_then(|i| self.options.get(i))
            .map(|o| o.label.clone());
        let selector = self.id.clone();
        let el = div()
            .id(self.id.clone())
            .debug_selector(move || selector.to_string())
            .flex()
            .items_center()
            .w_full()
            .h(theme.size.control)
            .px(theme.space.s3)
            .gap(theme.space.s2)
            .border(theme.line.strong)
            .rounded(theme.radius.button)
            .type_style(&theme.text.body);
        let press = Press::default().focusable(&focus).disabled(self.disabled);
        let el = match self.held {
            Some(held) => picture(el, &name, &layers, held, self.disabled, &theme).0,
            None => el
                .role(Role::ComboBox)
                .aria_label(name)
                .aria_expanded(expanded)
                .when(chosen.is_none(), |el| {
                    el.when_some(self.placeholder.clone(), |el, p| el.aria_placeholder(p))
                }),
        };
        let c = &theme.colors;
        let muted = if self.disabled {
            c.text_disabled
        } else {
            c.text_muted
        };
        let value = match chosen {
            Some(label) => div().child(label),
            None => div().text_color(muted).children(self.placeholder.clone()),
        };
        // The chevron stays `text-muted` in every state but disabled.
        let chevron = glyph(
            Icon::Chevron,
            false,
            IconSize::Md.of(&theme),
            muted,
            Pose::REST,
            &theme,
        );
        let el = el.child(value.flex_1().min_w_0().truncate()).child(chevron);
        let trigger = if self.held.is_some() {
            el
        } else {
            let spec = Spec {
                label: self.label.clone(),
                options: Rc::clone(&self.options),
                value: self.value,
                on_change: self.on_change.clone(),
            };
            let live = !self.disabled;
            let opener = |start: Start| {
                let (state, spec) = (state.clone(), spec.clone());
                move |window: &mut Window, cx: &mut App| {
                    if live {
                        open(&state, &spec, start, None, window, cx);
                    }
                }
            };
            let (click, down, up) = (
                opener(Start::Chosen),
                opener(Start::Chosen),
                opener(Start::Chosen),
            );
            let (first, last) = (opener(Start::First), opener(Start::Last));
            let typed = (state.clone(), spec);
            let el = el
                .key_context(ROVING)
                .on_action(move |_: &SelectNext, w, cx| down(w, cx))
                .on_action(move |_: &SelectPrev, w, cx| up(w, cx))
                .on_action(move |_: &SelectFirst, w, cx| first(w, cx))
                .on_action(move |_: &SelectLast, w, cx| last(w, cx))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(letter) = typed_letter(event).filter(|_| live) else {
                        return;
                    };
                    open(&typed.0, &typed.1, Start::Chosen, Some(letter), window, cx);
                    cx.stop_propagation();
                });
            let press = press.on_click(move |_: &ClickEvent, w, cx| click(w, cx));
            press.wire(el, &layers, window, cx)
        };
        let overlay = state.update(cx, |s, _| s.slot.render());
        div()
            .relative()
            .w_full()
            .child(trigger)
            .child(bounds.track())
            .children(overlay)
    }
}
