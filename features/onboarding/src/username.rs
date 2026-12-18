//! Choose your username (docs/04 §9.11: an onboarding page, a form field, a text field with
//! `at`, the rules checklist): once, right after a new account's first sign-in. The field
//! starts at the server's proposal; Continue (or Enter) checks the whole name, then the server
//! keeps it (`POST /v1/identity/username`); taken or reserved names say so beside the field,
//! a server that is down says so under the button with Try again. Chosen on another device
//! meanwhile (the session learns it from `GET /v1/identity/me`), it goes on by itself. A
//! session the server no longer takes (or an account turned off) isn't a name problem: the app
//! ends the session and the sign-in says why ([`UsernameEvent::SignedOut`]).

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable as _, Subscription, Task};
use kizuna_client_core::sign_in::{ApiFailure, Principal};
use kizuna_client_view::onboarding::username::{
    self, Answer, CONTINUE, FIELD, INTRO, RULES, SAVING, TITLE, UsernameForm,
};
use kizuna_session::{Observed, Session, Topic, observe_topic, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::form::{FormField, TextField, Trailing, rules};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::{TextEditor, TextEditorEvent};

use crate::names::USERNAME_VIEW;

/// What the screen tells the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsernameEvent {
    /// The username is kept (or was chosen already): go on.
    Done,
    /// The server no longer takes the session (or the account is turned off): the app ends it
    /// and the sign-in says `notice`.
    SignedOut { notice: &'static str },
}

/// The username step. Make it with `cx.new` and [`UsernameScreen::new`] once the session is
/// signed in as the new account.
pub struct UsernameScreen {
    session: Entity<Session>,
    form: UsernameForm,
    field: Entity<TextField>,
    continue_button: FocusHandle,
    retry: FocusHandle,
    done: bool,
    _saving: Option<Task<()>>,
    _account: Observed,
    _typed: Subscription,
}

impl EventEmitter<UsernameEvent> for UsernameScreen {}

/// The text typed in `field`.
fn typed(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

/// Shows `error` beside `field` (or clears it).
fn field_error(field: &Entity<TextField>, error: Option<&str>, cx: &mut App) {
    let editor = field.read(cx).editor().clone();
    let error = error.map(|e| SharedString::from(e.to_owned()));
    editor.update(cx, |e, cx| e.set_error(error, cx));
}

impl UsernameScreen {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextField::new(Trailing::None, cx, |cx| {
                TextEditor::single_line(FIELD, cx).leading(Icon::At)
            })
        });
        let proposal = session
            .read(cx)
            .account()
            .map(|a| a.principal.username.clone())
            .unwrap_or_default();
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| {
            e.update_editor(cx, |e| e.insert_text(&proposal));
        });
        let typed = cx.subscribe(&editor, |v, _, event: &TextEditorEvent, cx| match event {
            TextEditorEvent::Submit => v.confirm(cx),
            TextEditorEvent::Changed => {
                if v.form.typed() {
                    field_error(&v.field, None, cx);
                }
                // The checklist ticks.
                cx.notify();
            }
        });
        let account = observe_topic(&session, Topic::Account, cx, |v: &mut Self, _, cx| {
            let confirmed = v
                .session
                .read(cx)
                .account()
                .is_some_and(|a| a.principal.username_confirmed);
            if confirmed && !v.form.is_saving() {
                v.finish(cx);
            }
        });
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            session,
            form: UsernameForm::default(),
            field,
            continue_button: stop(cx),
            retry: stop(cx),
            done: false,
            _saving: None,
            _account: account,
            _typed: typed,
        }
    }

    /// Where keys start: the field.
    #[must_use]
    pub fn first_focus(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }

    /// The field (tests).
    #[must_use]
    pub const fn field(&self) -> &Entity<TextField> {
        &self.field
    }

    /// The form's state (tests).
    #[must_use]
    pub const fn form(&self) -> &UsernameForm {
        &self.form
    }

    fn announce(&self, text: impl Into<SharedString>, urgent: bool, cx: &mut Context<Self>) {
        let text = text.into();
        self.session
            .update(cx, |s, cx| s.announce(text, urgent, cx));
    }

    /// Continue, or Enter in the field.
    fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.form.submit(&typed(&self.field, cx)) else {
            self.show_problem(cx);
            return;
        };
        field_error(&self.field, None, cx);
        self.announce(SAVING, false, cx);
        let keeping = self.session.read(cx).confirm_username(name, cx);
        self._saving = Some(cx.spawn(async move |this, cx| {
            let answer = keeping.await;
            this.update(cx, |v, cx| v.answered(answer, cx)).ok();
        }));
        cx.notify();
    }

    fn answered(&mut self, answer: Result<Principal, ApiFailure>, cx: &mut Context<Self>) {
        self._saving = None;
        match self.form.answered(answer) {
            Answer::Kept(principal) => {
                let said = username::kept(&principal.username);
                self.session
                    .update(cx, |s, cx| s.update_principal(principal, cx));
                self.announce(said, false, cx);
                self.finish(cx);
            }
            Answer::Fixed => self.finish(cx),
            Answer::Refused => self.show_problem(cx),
            Answer::SignedOut { notice } => cx.emit(UsernameEvent::SignedOut { notice }),
        }
        cx.notify();
    }

    /// Why it wasn't kept: beside the field (a rule, taken), else under the button.
    fn show_problem(&mut self, cx: &mut Context<Self>) {
        if let Some(problem) = self.form.problem().cloned() {
            let beside = (!problem.retry).then_some(problem.text.as_str());
            field_error(&self.field, beside, cx);
            self.announce(problem.text, true, cx);
        }
        cx.notify();
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if !self.done {
            self.done = true;
            cx.emit(UsernameEvent::Done);
        }
    }
}

impl Render for UsernameScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(USERNAME_VIEW, cx);
        let typed = typed(&self.field, cx);
        let checklist = username::rules(&typed)
            .into_iter()
            .fold(rules("username-rules", RULES), |list, (rule, met)| {
                list.rule(rule, met)
            });
        let failed = self.form.problem().filter(|p| p.retry).map(|p| {
            inline_error("username-failed", p.text.clone())
                .focusable(&self.retry)
                .on_retry(cx.listener(|v, _, _, cx| v.confirm(cx)))
        });
        let gap = cx.theme().space.s2;
        div().id("username").size_full().child(
            page_body("username-page")
                .kind(PageKind::Onboarding)
                .child(headline("username-title", TITLE).intro(INTRO))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(gap)
                        .child(FormField::text("username-field", &self.field))
                        .child(checklist),
                )
                .child(
                    button("username-continue", CONTINUE)
                        .variant(ButtonStyle::Primary)
                        .focusable(&self.continue_button)
                        .loading(self.form.is_saving())
                        .on_click(cx.listener(|v, _, _, cx| v.confirm(cx))),
                )
                .children(failed),
        )
    }
}
