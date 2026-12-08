//! Dialogs and sheets: modal overlays over `scrim`.
//!
//! A dialog asks a question in the middle of the window; a sheet slides in
//! from the window's right side (from the bottom on compact windows) for a
//! longer task. Both are modal: focus moves to the safest action, Tab and
//! F6 stay inside, Esc or the close button closes them (a click on the scrim
//! too, except for alerts), and focus goes back to what opened them.
//! Screen readers get a modal dialog (an alert dialog for destructive
//! questions) named by the title and described by the text.
//!
//! An action can wait for something: [`DialogAction::disabled`] (dimmed,
//! skipped by Tab, still listed and announced unavailable, as other
//! disabled buttons), [`DialogAction::loading`] (a spinner over its label,
//! announced busy by that label, not clickable) and
//! [`DialogAction::keeps_open`] (it tells the owner without closing, so
//! the owner can show progress or an error and close it later). The owner
//! changes them while the dialog is open with [`Dialog::update_action`].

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogAction {
    pub id: SharedString,
    pub label: SharedString,
    pub style: ButtonStyle,
    /// Gets focus when the dialog opens (the safe choice).
    pub initial: bool,
    /// Unavailable: dimmed, skipped by Tab, announced unavailable.
    pub disabled: bool,
    /// Busy: a spinner over the label (which screen readers say, as busy);
    /// not clickable, keeps focus.
    pub loading: bool,
    /// Pressing it tells the owner without closing the dialog.
    pub keeps_open: bool,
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
            disabled: false,
            loading: false,
            keeps_open: false,
        }
    }

    /// Unavailable (or available again).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Busy (or done): give it a label that says so ("Creating…").
    #[must_use]
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Pressing it emits [`DialogEvent::Action`] and leaves the dialog open
    /// (the owner closes it when it is done).
    #[must_use]
    pub fn keeps_open(mut self) -> Self {
        self.keeps_open = true;
        self
    }

    /// Says `label` instead ("Create" → "Creating…").
    #[must_use]
    pub fn with_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Whether pressing it does anything now.
    #[must_use]
    pub fn available(&self) -> bool {
        !self.disabled && !self.loading
    }

    /// Focus this action when the dialog opens.
    #[must_use]
    pub fn initial(mut self) -> Self {
        self.initial = true;
        self
    }
}

/// What a dialog tells its owner. After an action it also closes
/// ([`DismissEvent`]), unless the action [`DialogAction::keeps_open`].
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
    /// close button (disabled actions can't take it). Call when it opens.
    pub fn focus_initial(&self, window: &mut Window, cx: &mut App) {
        let mut enabled = self.actions.iter().filter(|(a, _)| !a.disabled);
        let target = enabled
            .clone()
            .find(|(a, _)| a.initial)
            .or(enabled.next())
            .map_or(&self.close, |(_, h)| h);
        window.focus(target, cx);
    }

    /// Action `id`, as it is now.
    #[must_use]
    pub fn action_state(&self, id: &str) -> Option<&DialogAction> {
        self.actions
            .iter()
            .find(|(a, _)| a.id == id)
            .map(|(a, _)| a)
    }

    /// Changes action `id` while the dialog is open (disabled, loading, its
    /// label): `change` gets it and returns it as it should be (its id
    /// stays). False if there is no such action.
    pub fn update_action(
        &mut self,
        id: &str,
        change: impl FnOnce(DialogAction) -> DialogAction,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((action, _)) = self.actions.iter_mut().find(|(a, _)| a.id == id) else {
            return false;
        };
        let id = action.id.clone();
        let mut changed = change(action.clone());
        changed.id = id;
        if changed != *action {
            *action = changed;
            cx.notify();
        }
        true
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

    /// Presses action `id` (nothing while it is disabled or loading).
    fn run(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let Some(action) = self.action_state(&id) else {
            return;
        };
        if !action.available() {
            return;
        }
        let keeps_open = action.keeps_open;
        cx.emit(DialogEvent::Action(id));
        if !keeps_open {
            cx.emit(DismissEvent);
        }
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
                .disabled(a.disabled)
                .loading(a.loading)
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{DismissEvent, Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

    use super::*;

    /// "Cancel", then "Save" built by `save`, open in a window, focus moved
    /// in; what it emits is logged.
    fn open(
        cx: &mut TestAppContext,
        save: DialogAction,
    ) -> (
        Entity<Dialog>,
        Rc<RefCell<Vec<String>>>,
        &mut VisualTestContext,
    ) {
        cx.update(crate::init);
        let (dialog, cx) = cx.add_window_view(move |_, cx| {
            Dialog::new("Rename", Shape::Centre, cx)
                .action(
                    DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary),
                    cx,
                )
                .action(save, cx)
        });
        let log = Rc::new(RefCell::new(Vec::new()));
        let (acted, dismissed) = (log.clone(), log.clone());
        cx.update(|_, cx| {
            cx.subscribe(&dialog, move |_, e: &DialogEvent, _| {
                let DialogEvent::Action(id) = e;
                acted.borrow_mut().push(id.to_string());
            })
            .detach();
            cx.subscribe(&dialog, move |_, _: &DismissEvent, _| {
                dismissed.borrow_mut().push("dismissed".to_owned());
            })
            .detach();
        });
        cx.run_until_parked();
        dialog.update_in(cx, |d, window, cx| d.focus_initial(window, cx));
        cx.run_until_parked();
        (dialog, log, cx)
    }

    fn focused(cx: &mut VisualTestContext) -> String {
        cx.update(|window, cx| focus::focused_name(window, cx))
            .map_or_else(|| "nothing".into(), |n| n.to_string())
    }

    /// Enter clicks on key-up: both halves.
    fn press_enter(cx: &mut VisualTestContext) {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("enter").expect("a key"),
        });
        cx.run_until_parked();
    }

    fn save() -> DialogAction {
        DialogAction::new("save", "Save", ButtonStyle::Primary)
    }

    #[gpui::test]
    fn an_action_closes_the_dialog_by_default(cx: &mut TestAppContext) {
        let (_, log, cx) = open(cx, save().initial());
        assert_eq!(focused(cx), "button:Save");
        press_enter(cx);
        assert_eq!(*log.borrow(), ["save", "dismissed"]);
    }

    /// A disabled action can't be focused (Tab passes it, the dialog's
    /// first focus too) or pressed.
    #[gpui::test]
    fn a_disabled_action_is_skipped_and_does_nothing(cx: &mut TestAppContext) {
        let (dialog, log, cx) = open(cx, save().initial().disabled(true));
        assert_eq!(focused(cx), "button:Cancel", "the first enabled action");
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        assert_eq!(focused(cx), "button:Cancel", "Tab passes over Save");
        dialog.update(cx, |d, cx| d.run("save".into(), cx));
        assert!(log.borrow().is_empty());
        // Available again: it can be reached and pressed.
        dialog.update(cx, |d, cx| {
            assert!(d.update_action("save", |a| a.disabled(false), cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        assert_eq!(focused(cx), "button:Save");
        press_enter(cx);
        assert_eq!(*log.borrow(), ["save", "dismissed"]);
    }

    /// A busy action keeps focus and says its (busy) label, but pressing it
    /// does nothing.
    #[gpui::test]
    fn a_loading_action_keeps_focus_and_does_nothing(cx: &mut TestAppContext) {
        let (dialog, log, cx) = open(cx, save().initial());
        dialog.update(cx, |d, cx| {
            d.update_action("save", |a| a.loading(true).with_label("Saving…"), cx);
        });
        cx.run_until_parked();
        assert_eq!(focused(cx), "button:Saving…", "focus stays, named busy");
        press_enter(cx);
        assert!(log.borrow().is_empty());
        let state = dialog.read_with(cx, |d, _| d.action_state("save").cloned());
        let state = state.expect("the action");
        assert!(state.loading && !state.available());
        assert_eq!(state.label.as_ref(), "Saving…");
    }

    /// `keeps_open`: the owner hears it and the dialog stays.
    #[gpui::test]
    fn an_action_can_keep_the_dialog_open(cx: &mut TestAppContext) {
        let (_, log, cx) = open(cx, save().initial().keeps_open());
        press_enter(cx);
        press_enter(cx);
        assert_eq!(*log.borrow(), ["save", "save"], "no dismiss");
    }

    /// Updating keeps the id; an unknown id changes nothing.
    #[gpui::test]
    fn updating_an_action(cx: &mut TestAppContext) {
        let (dialog, _, cx) = open(cx, save());
        dialog.update(cx, |d, cx| {
            assert!(!d.update_action("nope", |a| a.disabled(true), cx));
            assert!(d.update_action(
                "save",
                |a| DialogAction::new("other", "Save now", a.style),
                cx
            ));
            let a = d.action_state("save").expect("kept its id");
            assert_eq!(a.label.as_ref(), "Save now");
            assert!(d.action_state("other").is_none());
        });
    }
}
