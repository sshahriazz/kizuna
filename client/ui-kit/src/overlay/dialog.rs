//! Dialogs and sheets: modal overlays over `scrim`.
//!
//! A dialog asks a question in the middle of the window; a sheet slides in
//! from the window's right side (from the bottom on compact windows) for a
//! longer task. Both are modal: focus moves to the safest action, Tab and
//! F6 stay inside, Esc or the close button closes them (a click on the scrim
//! too, except for alerts), and focus goes back to what opened them.
//! Screen readers get a modal dialog (an alert dialog for destructive
//! questions) named by the title and described by the text.

use gpui::{
    AnimationExt, AnyElement, AnyView, App, Context, DismissEvent, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px, relative,
};

use super::{Exit, Exits, Kind, layer};
use crate::button::{ButtonStyle, button, icon_button};
use crate::focus;
use crate::icon::Icon;
use crate::motion;
use crate::responsive::SizeClass;
use crate::theme::ActiveTheme;
use crate::tokens::{Elevation, radius, space};
use crate::typography::{self, TypographyExt};
use crate::{Dismiss, FocusNext, FocusPrev, NextRegion, PrevRegion};

/// Width of a side sheet (compact windows: full width).
const SHEET_WIDTH: f32 = 400.0;

/// Where a modal overlay sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A dialog in the middle of the window.
    Centre,
    /// A sheet from the right side (bottom on compact windows).
    Side,
}

impl Shape {
    #[must_use]
    pub fn kind(self) -> Kind {
        match self {
            Self::Centre => Kind::Dialog,
            Self::Side => Kind::Sheet,
        }
    }
}

/// One button in a dialog's footer.
#[derive(Debug, Clone)]
pub struct DialogAction {
    pub id: SharedString,
    pub label: SharedString,
    pub style: ButtonStyle,
    /// Gets focus when the dialog opens (the safe choice).
    pub initial: bool,
}

impl DialogAction {
    #[must_use]
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        style: ButtonStyle,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            style,
            initial: false,
        }
    }

    /// Focus this action when the dialog opens.
    #[must_use]
    pub fn initial(mut self) -> Self {
        self.initial = true;
        self
    }
}

/// What a dialog tells its owner. After an action it also closes
/// ([`DismissEvent`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogEvent {
    Action(SharedString),
}

pub struct Dialog {
    title: SharedString,
    body: Vec<SharedString>,
    content: Option<AnyView>,
    actions: Vec<(DialogAction, FocusHandle)>,
    close: FocusHandle,
    shape: Shape,
    alert: bool,
    container: FocusHandle,
    scroll: ScrollHandle,
    exit: Exit,
}

impl EventEmitter<DialogEvent> for Dialog {}

impl Exits for Dialog {
    fn exit(&self) -> &Exit {
        &self.exit
    }
}
impl EventEmitter<DismissEvent> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Dialog {
    pub fn new(title: impl Into<SharedString>, shape: Shape, cx: &mut App) -> Self {
        Self {
            title: title.into(),
            body: Vec::new(),
            content: None,
            actions: Vec::new(),
            close: cx.focus_handle().tab_stop(true),
            shape,
            alert: false,
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            exit: Exit::default(),
        }
    }

    /// A paragraph of text (also the dialog's description for screen readers).
    #[must_use]
    pub fn body(mut self, text: impl Into<SharedString>) -> Self {
        self.body.push(text.into());
        self
    }

    /// Content below the text (a form, a list).
    #[must_use]
    pub fn content(mut self, view: impl Into<AnyView>) -> Self {
        self.content = Some(view.into());
        self
    }

    /// A footer button, in order (put the primary action last).
    #[must_use]
    pub fn action(mut self, action: DialogAction, cx: &mut App) -> Self {
        self.actions
            .push((action, cx.focus_handle().tab_stop(true)));
        self
    }

    /// A destructive question: an alert dialog, which a click on the scrim
    /// does not close.
    #[must_use]
    pub fn alert(mut self) -> Self {
        self.alert = true;
        self
    }

    /// Moves focus in: the initial action, else the first action, else the
    /// close button. Call when it opens.
    pub fn focus_initial(&self, window: &mut Window, cx: &mut App) {
        let target = self
            .actions
            .iter()
            .find(|(a, _)| a.initial)
            .or(self.actions.first())
            .map_or(&self.close, |(_, h)| h);
        window.focus(target, cx);
    }

    #[must_use]
    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// Which control has focus: an action id or `"close"`.
    #[must_use]
    pub fn focused_name(&self, window: &Window) -> Option<String> {
        if self.close.is_focused(window) {
            return Some("close".into());
        }
        self.actions
            .iter()
            .find(|(_, h)| h.is_focused(window))
            .map(|(a, _)| a.id.to_string())
    }

    fn run(&mut self, id: SharedString, cx: &mut Context<Self>) {
        cx.emit(DialogEvent::Action(id));
        cx.emit(DismissEvent);
    }

    fn footer(&self, more_below: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.actions.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let buttons: Vec<_> = self
            .actions
            .iter()
            .map(|(a, handle)| {
                let id = a.id.clone();
                button(
                    gpui::ElementId::Name(a.id.clone()),
                    a.label.clone(),
                    a.style,
                    &self.exit.handle(handle),
                    &theme,
                )
                .on_click(cx.listener(move |d, _, _, cx| d.run(id.clone(), cx)))
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(space::S2))
                .p(px(space::S4))
                // Content scrolls on under the footer: a rule says so. The
                // rule's pixel is always there, only its colour changes, so
                // scrolling never resizes the dialog.
                .pt(px(space::S2 - 1.0))
                .border_t_1()
                .border_color(if more_below {
                    theme.colors.border_subtle
                } else {
                    gpui::transparent_black()
                })
                .children(buttons)
                .into_any_element(),
        )
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Exits: 180 ms, ease-exit (§7.3).
        let leaving = self.exit.progress(motion::BASE, window, cx);
        if self.exit.is_gone() {
            return div().into_any_element();
        }
        let theme = cx.theme().clone();
        let c = theme.colors;
        let compact = SizeClass::of(window) == SizeClass::Compact;
        let kind = self.shape.kind();
        let selector = match self.shape {
            Shape::Centre => "dialog",
            Shape::Side => "sheet",
        };
        let description = self.body.join(" ");
        // Last frame's scroll position: is there more above or below?
        let offset = self.scroll.offset().y;
        let max = self.scroll.max_offset().y;
        // Only with real overflow: GPUI clamps a wheel's offset at the next
        // layout, so a body with nothing to scroll can read as scrolled for
        // one frame.
        let more_above = max > px(0.5) && offset < px(-0.5);
        let more_below = max > px(0.5) && -offset < max - px(0.5);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::S3))
            .p(px(space::S4))
            // Same size with or without the rule (see the footer).
            .pb(px(space::S2 - 1.0))
            .border_b_1()
            .border_color(if more_above {
                c.border_subtle
            } else {
                gpui::transparent_black()
            })
            .child(
                div()
                    .id("dialog-title")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(self.title.clone())
                    .type_style(&typography::TITLE_2)
                    .child(self.title.clone()),
            )
            .when(self.shape == Shape::Side || self.actions.is_empty(), |d| {
                d.child(
                    icon_button(
                        "dialog-close",
                        Icon::X,
                        "Close",
                        &self.exit.handle(&self.close),
                        &theme,
                    )
                    .aria_keyshortcuts("Escape")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                )
            });
        let body = div()
            .id("dialog-body")
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(space::S4))
            // Room for the first field's focus ring.
            .pt(px(space::S1))
            .pb(px(space::S2))
            .type_style(&typography::BODY)
            .text_color(c.text_secondary)
            .children(
                self.body
                    .iter()
                    .enumerate()
                    .map(|(i, t)| crate::a11y::text(("dialog-text", i), t.clone())),
            )
            .children(self.content.clone());
        let footer = self.footer(more_below, cx);
        let mut panel = div()
            .id(selector)
            .debug_selector(move || selector.into())
            .track_focus(&self.container)
            .key_context("Dialog")
            .role(if self.alert {
                Role::AlertDialog
            } else {
                Role::Dialog
            })
            .aria_label(self.title.clone())
            .aria_description(description)
            .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DismissEvent)))
            .on_action(cx.listener(|d, _: &FocusNext, w, cx| {
                focus::trap_next(&d.container, w, cx);
            }))
            .on_action(cx.listener(|d, _: &FocusPrev, w, cx| {
                focus::trap_prev(&d.container, w, cx);
            }))
            // F6 does not leave a modal.
            .on_action(|_: &NextRegion, _, _| {})
            .on_action(|_: &PrevRegion, _, _| {})
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .border_1()
            .border_color(c.border_strong)
            .bg(c.bg_overlay)
            .text_color(c.text_primary)
            .shadow(theme.shadow(Elevation::Modal))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .child(crate::scroll::scrollbar("dialog-scrollbar", &self.scroll)),
            )
            .children(footer)
            .when(leaving.is_some(), |p| p.child(Exit::cover()));
        let place = div().size_full().flex();
        let placed: AnyElement = match (self.shape, compact) {
            (Shape::Centre, _) => {
                panel = panel
                    .w_full()
                    .max_w(px(440.0))
                    .max_h(relative(0.85))
                    .rounded(px(radius::XL));
                place
                    .items_center()
                    .justify_center()
                    .p(px(if compact { space::S4 } else { space::S8 }))
                    .child(panel.relative().with_animation(
                        "dialog-enter",
                        motion::spring_curve(motion::SPRING_GENTLE),
                        |d, t| d.opacity(t.min(1.0)).top(px(8.0 * (1.0 - t))),
                    ))
                    .into_any_element()
            }
            (Shape::Side, false) => {
                panel = panel
                    .h_full()
                    .w(px(SHEET_WIDTH))
                    .max_w(relative(0.9))
                    .rounded_l(px(radius::XL));
                place
                    .justify_end()
                    // Slides in from the window's edge.
                    .child(panel.relative().with_animation(
                        "sheet-enter",
                        motion::spring_curve(motion::SPRING_GENTLE),
                        |d, t| d.opacity(t.min(1.0)).left(px(SHEET_WIDTH * (1.0 - t))),
                    ))
                    .into_any_element()
            }
            (Shape::Side, true) => {
                panel = panel.w_full().h(relative(0.85)).rounded_t(px(radius::XL));
                place
                    .flex_col()
                    .justify_end()
                    .child(panel.relative().with_animation(
                        "sheet-enter",
                        motion::spring_curve(motion::SPRING_GENTLE),
                        |d, t| d.opacity(t.min(1.0)).top(relative(1.0 - t)),
                    ))
                    .into_any_element()
            }
        };
        let this = cx.entity().downgrade();
        let alert = self.alert;
        layer(
            kind,
            vec![self.scroll.clone()],
            Box::new(move |_, cx| {
                if !alert {
                    this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                }
            }),
            &theme,
            window,
            placed,
            leaving,
        )
        .into_any_element()
    }
}
