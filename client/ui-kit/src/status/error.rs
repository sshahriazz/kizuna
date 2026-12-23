//! Error states (docs/04 §9.8 *Error states*, §12).
//!
//! - **Inline**, next to what failed: `alert-circle` at `size-icon-sm` and what happened and
//!   what to do in `small`, both `danger-text`, `space-1-5` apart (the form's error line,
//!   `form::lines`), then a Small soft "Try again" with `refresh` when a retry can work. The
//!   line is an alert, read out assertively.
//! - **Screen**, when a pane couldn't load: the empty state's frame with `alert-circle` at
//!   `size-icon-empty` in `text-muted`; the headline says what happened, the sentence what to
//!   do; "Try again" is the primary action; an expandable "Details" row holds the error ID in
//!   `code`. An alert named by its headline, its sentence the description, read out
//!   assertively.
//! - **Permission denied**: the same frame with `lock` ("You don't have access to #design",
//!   and who to ask in the sentence); a status, read out politely (nothing failed).

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::details::details;
use super::{EmptyState, Placement, child_id, empty_state, kept_focus};
use crate::ActiveTheme as _;
use crate::button::{Button, ButtonStyle, button};
use crate::form::lines::error_line;
use crate::icon::Icon;
use crate::press::{Politeness, live};
use crate::traits::{Clickable as _, Sizable as _, Size};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// "Try again" with `refresh`, with element `id`, Tab stop `focus` and `handler`.
fn try_again(id: ElementId, focus: &FocusHandle, handler: Handler) -> Button {
    button(id, "Try again")
        .icon(Icon::Refresh)
        .focusable(focus)
        .on_click(move |event, window, cx| handler(event, window, cx))
}

/// An inline error. Build it with [`inline_error`].
#[derive(IntoElement)]
pub struct InlineError {
    id: ElementId,
    message: SharedString,
    on_retry: Option<Handler>,
    focus: Option<FocusHandle>,
}

/// An inline error saying `message` (what happened and what to do: "Couldn't load messages.
/// Check your connection and try again."), with element `id`.
#[must_use]
pub fn inline_error(id: impl Into<ElementId>, message: impl Into<SharedString>) -> InlineError {
    InlineError {
        id: id.into(),
        message: message.into(),
        on_retry: None,
        focus: None,
    }
}

impl InlineError {
    /// What "Try again" does; without it there is no "Try again" (a retry can't work).
    #[must_use]
    pub fn on_retry(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_retry = Some(Rc::new(handler));
        self
    }

    /// "Try again"'s Tab stop (the error keeps one of its own otherwise).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for InlineError {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = std::sync::Arc::clone(cx.theme());
        let line = error_line(child_id(&self.id, "line"), self.message, &theme);
        let retry = self.on_retry.map(|handler| {
            let focus = self
                .focus
                .unwrap_or_else(|| kept_focus(&self.id, "retry-focus", window, cx));
            try_again(child_id(&self.id, "retry"), &focus, handler)
                .variant(ButtonStyle::Soft)
                .size(Size::Small)
        });
        div()
            .id(self.id)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space.s3)
            // A long one wraps, whatever its row holds.
            .child(live(line, Politeness::Assertive).max_w_full())
            .children(retry)
    }
}

/// Which screen error it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Failed,
    Denied,
}

/// A screen error. Build it with [`screen_error`] or [`permission_denied`].
#[derive(IntoElement)]
pub struct ScreenError {
    id: ElementId,
    kind: Kind,
    headline: SharedString,
    sentence: SharedString,
    error_id: Option<SharedString>,
    placement: Placement,
    on_retry: Option<Handler>,
    focus: Option<FocusHandle>,
}

fn screen(
    id: ElementId,
    kind: Kind,
    headline: SharedString,
    sentence: SharedString,
) -> ScreenError {
    ScreenError {
        id,
        kind,
        headline,
        sentence,
        error_id: None,
        placement: Placement::default(),
        on_retry: None,
        focus: None,
    }
}

/// A pane that couldn't load: `headline` says what happened ("Couldn't load this channel"),
/// `sentence` what to do ("Check your connection and try again."), with element `id`.
#[must_use]
pub fn screen_error(
    id: impl Into<ElementId>,
    headline: impl Into<SharedString>,
    sentence: impl Into<SharedString>,
) -> ScreenError {
    screen(id.into(), Kind::Failed, headline.into(), sentence.into())
}

/// A pane you may not see: `headline` says so ("You don't have access to #design"), `sentence`
/// who to ask, with element `id`.
#[must_use]
pub fn permission_denied(
    id: impl Into<ElementId>,
    headline: impl Into<SharedString>,
    sentence: impl Into<SharedString>,
) -> ScreenError {
    screen(id.into(), Kind::Denied, headline.into(), sentence.into())
}

impl ScreenError {
    /// The error's ID, shown in `code` under an expandable "Details" row (§12).
    #[must_use]
    pub fn error_id(mut self, error_id: impl Into<SharedString>) -> Self {
        self.error_id = Some(error_id.into());
        self
    }

    /// What it fills (a main pane by default).
    #[must_use]
    pub const fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// What "Try again", its primary action, does (a screen error only).
    #[must_use]
    pub fn on_retry(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_retry = Some(Rc::new(handler));
        self
    }

    /// "Try again"'s Tab stop (the error keeps one of its own otherwise).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for ScreenError {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (glyph, role, politeness) = match self.kind {
            Kind::Failed => (Icon::AlertCircle, Role::Alert, Politeness::Assertive),
            Kind::Denied => (Icon::Lock, Role::Status, Politeness::Polite),
        };
        let mut frame: EmptyState =
            empty_state(child_id(&self.id, "frame"), glyph, self.headline.clone())
                .sentence(self.sentence.clone())
                .placement(self.placement);
        if let (Kind::Failed, Some(handler)) = (self.kind, self.on_retry) {
            let focus = self
                .focus
                .unwrap_or_else(|| kept_focus(&self.id, "retry-focus", window, cx));
            frame = frame.action(try_again(child_id(&self.id, "retry"), &focus, handler));
        }
        if let Some(error_id) = self.error_id {
            frame = frame.below(details(child_id(&self.id, "details"), error_id, window, cx));
        }
        let el = div()
            .id(self.id)
            .role(role)
            .aria_label(self.headline)
            .aria_description(self.sentence)
            .w_full()
            .child(frame);
        live(el, politeness)
    }
}
