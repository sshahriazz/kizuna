//! Dialogs and alert dialogs (docs/04 §9.9 *Dialog and alert dialog*, §7.3 rows 6–7): a modal
//! panel in the middle of the window over the scrim, rising 8 px as it fades in and fading
//! out where it is. The overlay surface at level 4, `radius-xl`; `size-dialog-sm` (a
//! question), `size-dialog-md` (a form or a setting) or `size-dialog-lg` (pickers, invites)
//! wide, full width less `compact-dialog-margin` each side in a compact window; up to 85 % of
//! the window tall.
//!
//! - **Header:** the title in `title`, and an `x` icon button at its end (not on alert
//!   dialogs), whose tooltip shows Esc.
//! - **Body:** `body` in `text-secondary`, sections `space-6` apart. It scrolls between the
//!   header and the footer, with a `line-divider` rule in `border-subtle` under the header and
//!   over the footer only while it scrolls. It follows focus: a control focus comes to is
//!   scrolled into sight, with its label.
//! - **Notice** ([`Dialog::notice`]): why an action didn't go, over the actions. It never
//!   scrolls, so it is seen however far the body has scrolled; the body gives it the room.
//! - **Footer:** its actions right-aligned, `space-2` apart, the primary last.
//!
//! Focus starts on the first field ([`Dialog::focus_first`]), or on the safe choice
//! ([`DialogAction::safe`], Cancel) when it asks a question; Tab and F6 stay inside; Esc, the
//! × or a press on the scrim closes it, and focus goes back to what opened it (its
//! [`Slot`](super::Slot)). An **alert dialog** ([`Dialog::alert`]) asks one question:
//! `size-dialog-sm`, no ×, a press on the scrim doesn't close it, and a destructive
//! confirmation is a danger button named with its verb ("Leave workspace").
//!
//! An action may wait for a choice ([`DialogAction::blocked_while`]): disabled, saying why.
//! An action answers with an [`Outcome`]: close, stay, or **busy**: its button shows the
//! loader, the others and the × are disabled, and nothing closes the dialog until its owner
//! calls [`Dialog::finish`].

mod parts;
mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, IntoElement,
    Pixels, Render, Role, ScrollHandle, SharedString, Window,
};

use super::surface::max_height;
use super::{Kind, Layer, OnDismiss, Overlay, Place, Shown};
use crate::ActiveTheme as _;
use crate::Theme;
use crate::button::{ButtonStyle, button, icon_button};
use crate::focus;
use crate::icon::Icon;
use crate::motion::choreography;
use crate::responsive::{SizeClass, WindowClass};
use crate::scroll::in_sight::Sight;
use crate::shortcuts::actions::DISMISS;
use crate::traits::{Clickable as _, Disableable as _};
use parts::Parts;

/// What a dialog's action did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Done: the dialog closes.
    Close,
    /// On its way: the dialog stays open, its button loading, until [`Dialog::finish`].
    Busy,
    /// Nothing to close for (a form that found an error and shows it).
    Stay,
}

type Run = Rc<dyn Fn(&mut Window, &mut App) -> Outcome>;
type Blocked = Rc<dyn Fn(&App) -> Option<SharedString>>;
type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Notice = Rc<dyn Fn(&mut Window, &mut App) -> Option<AnyElement>>;

/// One of a dialog's buttons. Build it with [`dialog_action`].
pub struct DialogAction {
    id: SharedString,
    label: SharedString,
    style: ButtonStyle,
    safe: bool,
    run: Run,
    blocked: Option<Blocked>,
}

/// An action labelled `label` (sentence case, its verb: "Leave workspace"), with element `id`.
/// Secondary, and it closes the dialog, until told otherwise.
#[must_use]
pub fn dialog_action(id: impl Into<SharedString>, label: impl Into<SharedString>) -> DialogAction {
    DialogAction {
        id: id.into(),
        label: label.into(),
        style: ButtonStyle::Secondary,
        safe: false,
        run: Rc::new(|_, _| Outcome::Close),
        blocked: None,
    }
}

impl DialogAction {
    /// Drawn in `style` (the dialog's one primary, or danger for a destructive confirmation).
    #[must_use]
    pub const fn variant(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// The safe choice (Cancel): focus starts on it when the dialog asks a question.
    #[must_use]
    pub const fn safe(mut self) -> Self {
        self.safe = true;
        self
    }

    /// Disabled while `blocked` gives a reason (heard as its description): a confirmation
    /// that waits for a choice ("Choose who to make the owner."). Asked each time the dialog
    /// draws; the dialog draws again when its body's view changes.
    #[must_use]
    pub fn blocked_while(
        mut self,
        blocked: impl Fn(&App) -> Option<SharedString> + 'static,
    ) -> Self {
        self.blocked = Some(Rc::new(blocked));
        self
    }

    /// What pressing it does, and what then happens to the dialog.
    #[must_use]
    pub fn on_press(mut self, run: impl Fn(&mut Window, &mut App) -> Outcome + 'static) -> Self {
        self.run = Rc::new(run);
        self
    }
}

/// How wide a dialog is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum DialogSize {
    /// A question: `size-dialog-sm`.
    Small,
    /// A form or a setting: `size-dialog-md`.
    #[default]
    Medium,
    /// Pickers and invites: `size-dialog-lg`.
    Large,
}

impl DialogSize {
    /// Its width in `theme`.
    #[must_use]
    pub const fn width(self, theme: &Theme) -> Pixels {
        match self {
            Self::Small => theme.size.dialog_sm,
            Self::Medium => theme.size.dialog_md,
            Self::Large => theme.size.dialog_lg,
        }
    }
}

/// A dialog. Build it with [`Dialog::new`] in a [`Slot`](super::Slot)'s `open`, with
/// [`Kind::Dialog`].
pub struct Dialog {
    title: SharedString,
    size: DialogSize,
    alert: bool,
    pinned: Option<Draw>,
    body: Option<Draw>,
    notice: Option<Notice>,
    actions: Vec<(DialogAction, FocusHandle)>,
    close: FocusHandle,
    first: Option<FocusHandle>,
    /// The action on its way.
    busy: Option<usize>,
    shown: Shown,
    container: FocusHandle,
    scroll: ScrollHandle,
    sight: Sight,
}

impl EventEmitter<DismissEvent> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for Dialog {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    /// Not while an action is on its way: as for Esc, the × and the scrim.
    fn may_dismiss(&self) -> bool {
        self.busy.is_none()
    }

    /// The first field, the safe choice, the first action, the ×, in that order.
    fn first_focus(&self, _: &App) -> FocusHandle {
        let safe = self.actions.iter().find(|(a, _)| a.safe);
        self.first
            .clone()
            .or_else(|| safe.or(self.actions.first()).map(|(_, f)| f.clone()))
            .unwrap_or_else(|| {
                if self.alert {
                    self.container.clone()
                } else {
                    self.close.clone()
                }
            })
    }
}

impl Dialog {
    /// A dialog titled `title` (what screen readers call it, too).
    pub fn new(title: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let close = cx.focus_handle().tab_stop(true);
        focus::name(&close, "dialog:close", cx);
        Self {
            title: title.into(),
            size: DialogSize::Medium,
            alert: false,
            pinned: None,
            body: None,
            notice: None,
            actions: Vec::new(),
            close,
            first: None,
            busy: None,
            shown: Shown::new(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            sight: Sight::default(),
        }
    }

    #[must_use]
    pub const fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// An alert dialog: one question, `size-dialog-sm`, no ×, and a press on the scrim
    /// doesn't close it.
    #[must_use]
    pub const fn alert(mut self) -> Self {
        self.alert = true;
        self.size = DialogSize::Small;
        self
    }

    /// What its body draws, each time it renders (its fields are the caller's).
    #[must_use]
    pub fn body(mut self, body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.body = Some(Rc::new(body));
        self
    }

    /// What stays over its body while the body scrolls (a search's field and filters), drawn
    /// each time it renders.
    #[must_use]
    pub fn pinned(mut self, draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.pinned = Some(Rc::new(draw));
        self
    }

    /// What stays in sight under its body, over its actions, while `draw` gives something: why
    /// Save didn't go, or what changed meanwhile (a live region, so it is heard too). Asked
    /// each time the dialog draws, which it does when its body's view changes.
    #[must_use]
    pub fn notice(
        mut self,
        draw: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + 'static,
    ) -> Self {
        self.notice = Some(Rc::new(draw));
        self
    }

    /// The body's scroll, so the owner can keep the keyboard's row in it in view
    /// ([`IntoView`](crate::scroll::IntoView)).
    #[must_use]
    pub const fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// Its actions, in order: the primary last.
    #[must_use]
    pub fn actions(
        mut self,
        actions: impl IntoIterator<Item = DialogAction>,
        cx: &mut Context<Self>,
    ) -> Self {
        for action in actions {
            let handle = cx.focus_handle().tab_stop(true);
            focus::name_with(&handle, || format!("dialog:{}", action.id), cx);
            self.actions.push((action, handle));
        }
        self
    }

    /// Where focus starts: its first field.
    #[must_use]
    pub fn focus_first(mut self, handle: &FocusHandle) -> Self {
        self.first = Some(handle.clone());
        self
    }

    /// Where focus goes when nothing in the body is left to hold it (the last item of a list
    /// in it went): the ×, or the dialog itself for an alert, which has none.
    #[must_use]
    pub fn last_resort(&self) -> FocusHandle {
        if self.alert {
            self.container.clone()
        } else {
            self.close.clone()
        }
    }

    /// Whether action `id`'s button has focus.
    #[must_use]
    pub fn action_focused(&self, id: &str, window: &Window) -> bool {
        let named = |a: &DialogAction| a.id.as_ref() == id;
        self.actions
            .iter()
            .any(|(a, focus)| named(a) && focus.is_focused(window))
    }

    /// Whether an action is on its way.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    /// The busy action is done: the dialog closes (`close`) or stays open, usable again (it
    /// failed and says so).
    pub fn finish(&mut self, close: bool, cx: &mut Context<Self>) {
        self.busy = None;
        if close {
            cx.emit(DismissEvent);
        }
        cx.notify();
    }

    /// Action `index` answered `outcome`.
    fn answered(&mut self, index: usize, outcome: Outcome, cx: &mut Context<Self>) {
        match outcome {
            Outcome::Close => cx.emit(DismissEvent),
            Outcome::Busy => {
                self.busy = Some(index);
                cx.notify();
            }
            Outcome::Stay => {}
        }
    }

    /// Esc, the × and the scrim close it, except while an action is on its way.
    fn dismisser(cx: &Context<Self>) -> OnDismiss {
        let this = cx.weak_entity();
        Rc::new(move |_, cx| {
            this.update(cx, |dialog, cx| {
                if dialog.busy.is_none() {
                    cx.emit(DismissEvent);
                }
            })
            .ok();
        })
    }

    /// Its actions' buttons, and its × (none on an alert dialog).
    fn buttons(
        &self,
        dismiss: &OnDismiss,
        cx: &Context<Self>,
    ) -> (Vec<AnyElement>, Option<AnyElement>) {
        let this = cx.weak_entity();
        let busy = self.busy;
        let buttons = self
            .actions
            .iter()
            .enumerate()
            .map(|(i, (action, focus))| {
                let (run, this) = (Rc::clone(&action.run), this.clone());
                let blocked = action.blocked.as_ref().and_then(|b| b(cx));
                let button = button(action.id.clone(), action.label.clone())
                    .variant(action.style)
                    .focusable(&self.shown.handle(focus))
                    .loading(busy == Some(i))
                    .disabled(busy.is_some_and(|b| b != i) || blocked.is_some());
                let button = match blocked {
                    Some(why) => button.reason(why),
                    None => button,
                };
                button
                    .on_click(move |_, window, cx| {
                        // Run outside the dialog's update: the action may read or change it.
                        let outcome = run(window, cx);
                        this.update(cx, |d, cx| d.answered(i, outcome, cx)).ok();
                    })
                    .into_any_element()
            })
            .collect();
        let close = (!self.alert).then(|| {
            let dismiss = Rc::clone(dismiss);
            icon_button("dialog-close", Icon::X, "Close")
                .shortcut(DISMISS)
                .focusable(&self.shown.handle(&self.close))
                .disabled(busy.is_some())
                .on_click(move |_, window, cx| dismiss(window, cx))
                .into_any_element()
        });
        (buttons, close)
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::dialog(&theme.motion);
        let stage = self.shown.stage(Kind::Dialog, &entrance, window, cx);
        let dismiss = Self::dismisser(cx);
        let (buttons, close) = self.buttons(&dismiss, cx);
        let pinned = self.pinned.clone().map(|draw| draw(window, cx));
        let body = self.body.clone().map(|draw| draw(window, cx));
        let notice = self.notice.clone().and_then(|draw| draw(window, cx));
        let compact = WindowClass::of(window, cx).width == SizeClass::Compact;
        let width = if compact {
            window.viewport_size().width - theme.layout.compact_dialog_margin * 2.
        } else {
            self.size.width(&theme)
        };
        let parts = Parts {
            title: self.title.clone(),
            close,
            pinned,
            body,
            notice,
            buttons,
            width,
            max_height: max_height(window, &theme),
            scroll: Some((self.scroll.clone(), self.sight.clone())),
            scrolls: self.scroll.max_offset().y > Pixels::ZERO,
        };
        let role = if self.alert {
            Role::AlertDialog
        } else {
            Role::Dialog
        };
        let layer = Layer::new(
            "dialog",
            Kind::Dialog,
            &self.shown,
            &self.container,
            dismiss,
        )
        .place(Place::Centred)
        .role(role, self.title.clone())
        .child(parts::panel(parts, &theme));
        let layer = if self.alert {
            layer.keep_on_outside_press()
        } else {
            layer
        };
        layer.render(&stage, window, cx)
    }
}
