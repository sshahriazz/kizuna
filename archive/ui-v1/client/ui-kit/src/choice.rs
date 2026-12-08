//! Choice controls (§9, §10): checkbox (with a mixed state), switch, radio
//! group, tabs and the select button.
//!
//! Each is one focusable row whose label is part of the target, so a click
//! on the text works too. Space (or Enter) toggles a checkbox or switch;
//! radio groups and tab lists are one tab stop each, moved with the arrow
//! keys, Home and End (wrap them with [`crate::focus::roving`]), and select
//! as focus moves. Disabled ones are 40 % opacity, skipped by Tab and
//! announced as unavailable. The checkmark and the switch knob move with
//! `spring-snappy` when the value changes (still under reduce motion).

use std::rc::Rc;

use gpui::{
    AnimationExt, App, ClickEvent, Div, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, Window, div, prelude::*, px,
};

use crate::button::{Button, ButtonStyle, button};
use crate::focus::RovingList;
use crate::icon::{self, Icon};
use crate::motion;
use crate::theme::{ActiveTheme, Theme};
use crate::tokens::{radius, space};
use crate::typography::{self, TypographyExt};

use crate::press::OnClick;

/// The row every choice control sits in: focus, label, disabled, click.
#[allow(clippy::too_many_arguments)]
fn row(
    id: ElementId,
    role: Role,
    label: SharedString,
    focus: &FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let c = theme.colors;
    let base = div()
        .id(id)
        .role(role)
        .aria_label(label)
        .flex()
        .items_center()
        .gap(px(space::S2))
        .py(px(space::S1))
        .px(px(space::S1_5))
        // The hover fill reaches past the control, but the control itself
        // lines up with the field labels and hints around it.
        .mx(px(-space::S1_5))
        .rounded(px(radius::MD))
        .type_style(&typography::BODY)
        .text_color(c.text_primary);
    crate::press::Press {
        on_hover: None,
        focus: Some(focus.clone()),
        disabled,
        on_click,
    }
    .wire(base, crate::press::Feel::layer(theme), theme, window, cx)
}

// ── checkbox ────────────────────────────────────────────────────────────────

/// A checkbox's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Off,
    On,
    /// Some of what it stands for is on ("select all" over a partial list).
    Mixed,
}

impl Check {
    #[must_use]
    pub fn toggled(self) -> Toggled {
        match self {
            Self::Off => Toggled::False,
            Self::On => Toggled::True,
            Self::Mixed => Toggled::Mixed,
        }
    }

    /// What a click makes it (mixed → on).
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off | Self::Mixed => Self::On,
        }
    }
}

/// A 16-px box (`border.control`; checked: `accent.solid` with a check) and
/// its label.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    value: Check,
    focus: FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
}

#[must_use]
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: Check,
    focus: &FocusHandle,
) -> Checkbox {
    Checkbox {
        id: id.into(),
        label: label.into(),
        value,
        focus: focus.clone(),
        disabled: false,
        on_click: None,
    }
}

impl Checkbox {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs on a click or Space; set the next value ([`Check::next`]).
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let changes = motion::changes((self.id.clone(), "value"), &self.value, window, cx);
        crate::focus::name_with(&self.focus, || format!("checkbox:{}", self.label), cx);
        let mark = match self.value {
            Check::Off => None,
            Check::On => Some(Icon::Check),
            Check::Mixed => Some(Icon::Minus),
        };
        let filled = mark.is_some();
        let mark = mark.map(|m| {
            icon::icon(m, c.text_on_accent)
                .size(px(12.0))
                .with_animation(
                    ElementId::NamedInteger(format!("{}-change", self.id).into(), changes as u64),
                    motion::spring_curve(motion::SPRING_SNAPPY),
                    move |svg, t| {
                        let t = if changes == 0 { 1.0 } else { t };
                        svg.size(px(12.0 * t.clamp(0.0, 1.2)))
                    },
                )
        });
        let box_ = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(radius::SM))
            .border_1()
            .border_color(if filled {
                c.accent_solid
            } else {
                c.border_control
            })
            .when(filled, |d| d.bg(c.accent_solid))
            .children(mark);
        row(
            self.id,
            Role::CheckBox,
            self.label.clone(),
            &self.focus,
            self.disabled,
            self.on_click,
            &theme,
            window,
            cx,
        )
        .aria_toggled(self.value.toggled())
        .child(box_)
        .child(div().flex_1().min_w_0().child(self.label))
    }
}

// ── switch ──────────────────────────────────────────────────────────────────

/// Width of a switch's track.
pub const TRACK_W: f32 = 32.0;
/// Side of a checkbox's box and a radio's circle.
pub const MARK: f32 = 16.0;
const TRACK_H: f32 = 20.0;
const KNOB: f32 = 14.0;
const INSET: f32 = (TRACK_H - KNOB) / 2.0;

/// An on/off switch for a setting that applies at once: a 32 × 20 track
/// (`border.control` off, `accent.solid` on) with a sliding knob, then its
/// label.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    on: bool,
    focus: FocusHandle,
    disabled: bool,
    on_click: Option<OnClick>,
}

#[must_use]
pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    focus: &FocusHandle,
) -> Switch {
    Switch {
        id: id.into(),
        label: label.into(),
        on,
        focus: focus.clone(),
        disabled: false,
        on_click: None,
    }
}

impl Switch {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs on a click or Space; flip the setting.
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let on = self.on;
        crate::focus::name_with(&self.focus, || format!("switch:{}", self.label), cx);
        let changes = motion::changes((self.id.clone(), "value"), &on, window, cx);
        let (from, to) = {
            let (off_x, on_x) = (INSET, TRACK_W - KNOB - INSET);
            if on { (off_x, on_x) } else { (on_x, off_x) }
        };
        let knob = div()
            .debug_selector({
                let id = self.id.clone();
                move || format!("{id}-knob")
            })
            .absolute()
            .top(px(INSET))
            .size(px(KNOB))
            .rounded_full()
            .bg(if on { c.text_on_accent } else { c.bg_app })
            .with_animation(
                ElementId::NamedInteger(format!("{}-change", self.id).into(), changes as u64),
                motion::spring_curve(motion::SPRING_SNAPPY),
                move |d, t| {
                    let t = if changes == 0 { 1.0 } else { t };
                    d.left(px(from + (to - from) * t))
                },
            );
        let track = div()
            .flex_none()
            .relative()
            .w(px(TRACK_W))
            .h(px(TRACK_H))
            .rounded_full()
            .bg(if on { c.accent_solid } else { c.border_control })
            .child(knob);
        row(
            self.id,
            Role::Switch,
            self.label.clone(),
            &self.focus,
            self.disabled,
            self.on_click,
            &theme,
            window,
            cx,
        )
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .child(track)
        .child(div().flex_1().min_w_0().child(self.label))
    }
}

// ── radio group ─────────────────────────────────────────────────────────────

/// A radio group named `label`: one of `options`, the `selected` one filled.
/// One tab stop; wrap it with [`crate::focus::roving`] (`Axis::Both`) and
/// select in its `on_move` so arrows move and select. `on_select` handles
/// clicks.
#[allow(clippy::too_many_arguments)]
pub fn radio_group(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    options: &[SharedString],
    selected: usize,
    list: &RovingList,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let on_select = Rc::new(on_select);
    let rows = options
        .iter()
        .enumerate()
        .map(|(i, option)| {
            let is_on = i == selected;
            let on_select = on_select.clone();
            let dot = radio_mark(is_on, theme);
            row(
                ElementId::NamedInteger(format!("{id}-option").into(), i as u64),
                Role::RadioButton,
                option.clone(),
                &list.handle(i),
                false,
                Some(Rc::new(
                    move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
                        on_select(i, w, cx);
                    },
                )),
                theme,
                window,
                cx,
            )
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .aria_position_in_set(i + 1)
            .aria_size_of_set(options.len())
            .child(dot)
            .child(option.clone())
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(space::S0_5))
        .children(rows)
}

// ── tabs ────────────────────────────────────────────────────────────────────

/// A tab list named `label`: `tabs` in a row over a 1-px rule, the
/// `selected` one in `text.primary` over a 2-px `accent.solid` bar. One tab
/// stop; wrap it with [`crate::focus::roving`] (`Axis::Horizontal`) and
/// select in its `on_move` (tabs follow focus). Put the content in a
/// [`tab_panel`].
#[allow(clippy::too_many_arguments)]
pub fn tabs(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tabs: &[SharedString],
    selected: usize,
    list: &RovingList,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let c = theme.colors;
    let id: ElementId = id.into();
    let on_select = Rc::new(on_select);
    let items = tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let is_on = i == selected;
            let on_select = on_select.clone();
            let tab = div()
                .id(ElementId::NamedInteger(
                    format!("{id}-tab").into(),
                    i as u64,
                ))
                .role(Role::Tab)
                .aria_label(tab.clone())
                .aria_selected(is_on)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(tabs.len())
                .relative()
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(space::S3))
                .rounded_t(px(radius::MD))
                .type_style(if is_on {
                    &typography::BODY_STRONG
                } else {
                    &typography::BODY
                })
                .text_color(if is_on {
                    c.text_primary
                } else {
                    c.text_secondary
                })
                .child(tab.clone())
                .when(is_on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(px(space::S2))
                            .right(px(space::S2))
                            .h(px(2.0))
                            .rounded_full()
                            .bg(c.accent_solid),
                    )
                });
            crate::press::Press {
                on_hover: None,
                focus: Some(list.handle(i)),
                disabled: false,
                on_click: Some(Rc::new(
                    move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
                        on_select(i, w, cx);
                    },
                )),
            }
            .wire(tab, crate::press::Feel::layer(theme), theme, window, cx)
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .role(Role::TabList)
        .aria_label(label)
        .flex()
        .flex_wrap()
        .gap(px(space::S1))
        .border_b_1()
        .border_color(c.border_subtle)
        .children(items)
}

/// The content of the selected tab, named like it.
pub fn tab_panel(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div().id(id).role(Role::TabPanel).aria_label(label)
}

// ── select ──────────────────────────────────────────────────────────────────

/// The button of a select: `label: value ▾` (named that way for screen
/// readers), opening a menu of choices with the current one checked
/// ([`crate::menu::ContextMenu::below`]). Set `aria_expanded` while open.
pub fn select_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    focus: &FocusHandle,
    theme: &Theme,
) -> Button {
    let (label, value) = (label.into(), value.into());
    button(id, value.clone(), ButtonStyle::Secondary, focus, theme)
        .spoken(format!("{label}: {value}"))
        .trailing_icon(Icon::ChevronDown)
        // Its own width (never stretched by a form column), at least wide
        // enough that a column of selects lines up; value left, chevron
        // right.
        .self_start()
        .min_w(px(128.0))
}

/// A select: its [`select_button`] and where the button was drawn, so its
/// menu opens below it (from the keyboard too). Open the menu with
/// [`crate::menu::open_below`].
pub struct Select {
    pub focus: FocusHandle,
    pub at: crate::overlay::TriggerBounds,
    compact: bool,
}

impl Select {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            at: crate::overlay::TriggerBounds::default(),
            compact: false,
        }
    }

    /// 28 px tall, for a filter over a list or a toolbar.
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// The button, named "`label`: `value`"; `open` while its menu is.
    pub fn render(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        open: bool,
        theme: &Theme,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        div()
            .relative()
            .flex_none()
            .child(
                select_button(id, label, value, &self.focus, theme)
                    .when(self.compact, Button::compact)
                    .aria_expanded(open)
                    .on_click(on_click),
            )
            .child(self.at.track())
    }
}

// ── marks ───────────────────────────────────────────────────────────────────

/// A checkbox's box, for a row that is chosen as a whole (a person to add):
/// the row carries the role and the state; this is only the picture.
pub fn check_mark(on: bool, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(if on { c.accent_solid } else { c.border_control })
        .when(on, |d| {
            d.bg(c.accent_solid)
                .child(icon::icon(Icon::Check, c.text_on_accent).size(px(12.0)))
        })
}

/// A radio button's circle, for a row or card that is chosen as a whole.
pub fn radio_mark(on: bool, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded_full()
        .border_1()
        .border_color(if on { c.accent_solid } else { c.border_control })
        .when(on, |d| {
            d.bg(c.accent_solid)
                .child(div().size(px(6.0)).rounded_full().bg(c.text_on_accent))
        })
}

// ── grid cells ──────────────────────────────────────────────────────────────

/// A checkbox cell in a grid. Build it with [`check_cell`].
#[derive(IntoElement)]
pub struct CheckCell {
    base: Stateful<Div>,
    press: crate::press::Press,
    on: bool,
    current: bool,
}

crate::press::pressable_element!(CheckCell);

/// A `CheckBox` cell named `label`, ticked when `on`, filling its slot in
/// a grid (a permission per role). The grid keeps focus and moves a
/// cursor: mark the cursor's cell [`current`](CheckCell::current).
pub fn check_cell(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> CheckCell {
    CheckCell {
        base: div()
            .id(id)
            .role(Role::CheckBox)
            .aria_label(label.into())
            .aria_toggled(if on { Toggled::True } else { Toggled::False }),
        press: crate::press::Press::default(),
        on,
        current: false,
    }
}

impl CheckCell {
    /// The grid's cursor while the grid has focus (the active
    /// descendant): drawn with the focus ring, since the grid's focus is
    /// here.
    #[must_use]
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

impl RenderOnce for CheckCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme: Theme = cx.theme().clone();
        let c = theme.colors;
        let base = self
            .base
            .when(self.current, |d| {
                d.aria_active_descendant()
                    .bg(c.bg_hover)
                    .shadow(theme.shadow(crate::tokens::Elevation::FocusRing))
            })
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .child(check_mark(self.on, &theme));
        self.press
            .wire(base, crate::press::Feel::layer(&theme), &theme, window, cx)
    }
}
