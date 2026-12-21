//! The "Create a workspace" page (the rail's tile, docs/04 §9.5): the create form under the
//! header's title, then "Join with an invite". The app hands in S19's join screen for that part
//! ([`NewWorkspaceScreen::with_join`], G79): the link or code is looked up first and the
//! invite previewed (the workspace, who invited you, its members and expiry) before Accept
//! invite joins. Without it (tests, a host that has none) the part joins at once. Each form submits with Enter in its field or
//! its button; a rule broken shows beside the field and clears as the person types; anything
//! else shows under the button, with Try again when trying again may help.

use gpui::{AnyView, Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_client_view::workspaces::create::{
    self, CODE, CREATE, CreateAccess, CreateForm, JoinForm, KIND, KINDS, NAME, NewWorkspaceModel,
    kind_hint,
};
use kizuna_client_view::workspaces::failure::Failure;
use kizuna_session::invites::EMPTY;
use kizuna_session::{Feed, Intent, Session, SessionEvent, WorkspaceId, rendered};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{radio, radio_group};
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{callout, inline_error};

use crate::names::NEW_WORKSPACE_VIEW;

/// What the page asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewWorkspaceEvent {
    /// A workspace was created or joined: open it.
    Opened(WorkspaceId),
}

/// The page. Make it with `cx.new` and [`NewWorkspaceScreen::new`] when the place opens.
pub struct NewWorkspaceScreen {
    session: Entity<Session>,
    model: Feed<NewWorkspaceModel>,
    create: CreateForm,
    join: JoinForm,
    name: Entity<TextField>,
    code: Entity<TextField>,
    create_button: FocusHandle,
    join_button: FocusHandle,
    retry: FocusHandle,
    create_retry: FocusHandle,
    join_retry: FocusHandle,
    /// Only the create form, inside another page (the first run, S19): no page of its own.
    create_only: bool,
    /// S19's join screen, handed in by the app: the join part with its preview (G79).
    join_view: Option<AnyView>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<NewWorkspaceEvent> for NewWorkspaceScreen {}

fn model(screen: &mut NewWorkspaceScreen) -> &mut Feed<NewWorkspaceModel> {
    &mut screen.model
}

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

impl NewWorkspaceScreen {
    /// Only the create form, for a page that has its own way to join (the first run, S19).
    pub fn create_only(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let mut screen = Self::new(session, cx);
        screen.create_only = true;
        screen
    }

    /// The page, its join part being `join` (S19's join screen, embedded: a preview before
    /// joining, G79). What it joins is the join screen's to tell.
    pub fn with_join(session: Entity<Session>, join: AnyView, cx: &mut Context<Self>) -> Self {
        let mut screen = Self::new(session, cx);
        screen.join_view = Some(join);
        screen
    }

    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextField::single_line(NAME, cx));
        let code = cx.new(|cx| {
            let field = TextField::single_line(CODE, cx);
            field
                .editor()
                .update(cx, |e, cx| e.set_hint(Some(EMPTY.into()), cx));
            field
        });
        let name_editor = name.read(cx).editor().clone();
        let code_editor = code.read(cx).editor().clone();
        let subscriptions = vec![
            cx.subscribe(
                &name_editor,
                |v, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Submit => v.create(cx),
                    TextEditorEvent::Changed => {
                        if v.create.error.as_ref().is_some_and(|e| e.invalid) {
                            v.create.error = None;
                            field_error(&v.name, None, cx);
                        }
                    }
                },
            ),
            cx.subscribe(&code_editor, |v, _, event: &TextEditorEvent, cx| {
                match event {
                    TextEditorEvent::Submit => v.join(cx),
                    TextEditorEvent::Changed => {
                        // Wrong whatever comes next: say so as it is typed.
                        let wrong = JoinForm::check(&typed(&v.code, cx));
                        v.join.error = wrong.map(Failure::invalid);
                        field_error(&v.code, wrong, cx);
                        cx.notify();
                    }
                }
            }),
            cx.subscribe(&session, |v, _, event: &SessionEvent, cx| {
                if let SessionEvent::Reply(id, result) = event {
                    v.answered(*id, result, cx);
                }
            }),
        ];
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let screen = Self {
            model: Feed::new(&session, (), model, cx),
            session,
            create: CreateForm::default(),
            join: JoinForm::default(),
            name,
            code,
            create_button: stop(cx),
            join_button: stop(cx),
            retry: stop(cx),
            create_retry: stop(cx),
            join_retry: stop(cx),
            create_only: false,
            join_view: None,
            _subscriptions: subscriptions,
        };
        if screen.model.model().ask_policy {
            screen.ask_policy(cx);
        }
        screen
    }

    /// The create form's state (tests).
    #[must_use]
    pub const fn create_form(&self) -> &CreateForm {
        &self.create
    }

    /// The name field (the host's focus, tests).
    #[must_use]
    pub const fn name_field(&self) -> &Entity<TextField> {
        &self.name
    }

    /// The code field (tests).
    #[must_use]
    pub const fn code_field(&self) -> &Entity<TextField> {
        &self.code
    }

    fn ask_policy(&self, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::RefreshWorkspaces, cx);
        });
    }

    /// "Create workspace", or Enter in the name.
    fn create(&mut self, cx: &mut Context<Self>) {
        if self.model.model().access != CreateAccess::Allowed {
            return;
        }
        let Some((intent, name)) = self.create.create(&typed(&self.name, cx)) else {
            let invalid = self.create.error.as_ref().filter(|e| e.invalid);
            field_error(&self.name, invalid.map(|e| e.text.as_str()), cx);
            cx.notify();
            return;
        };
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.create.sent(&outcome);
        // Said only once it is on its way (a refusal says why instead).
        if self.create.is_creating() {
            self.session
                .update(cx, |s, cx| s.announce(create::creating(&name), false, cx));
        }
        cx.notify();
    }

    /// "Join workspace", or Enter in the code.
    fn join(&mut self, cx: &mut Context<Self>) {
        let Some(intent) = self.join.join(&typed(&self.code, cx)) else {
            let invalid = self.join.error.as_ref().filter(|e| e.invalid);
            field_error(&self.code, invalid.map(|e| e.text.as_str()), cx);
            cx.notify();
            return;
        };
        field_error(&self.code, None, cx);
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.join.sent(&outcome);
        cx.notify();
    }

    /// The server answered command `id`: the workspace made or joined opens (the host lands
    /// focus on the sidebar's head, naming it); a failure shows. Other commands' answers change
    /// nothing.
    fn answered(
        &mut self,
        id: kizuna_session::CommandId,
        result: &Result<kizuna_session::Reply, kizuna_session::BackendError>,
        cx: &mut Context<Self>,
    ) {
        if !self.create.waits_for(id) && !self.join.waits_for(id) {
            return;
        }
        let (opened, said) = if let Some((workspace, _)) = self.create.answered(id, result) {
            (Some(workspace), None)
        } else if let Some((workspace, name)) = self.join.answered(id, result) {
            (Some(workspace), Some(create::joined(&name)))
        } else {
            // It failed: a rule broken goes beside its field.
            let create = self.create.error.as_ref().filter(|e| e.invalid);
            field_error(&self.name, create.map(|e| e.text.as_str()), cx);
            let join = self.join.error.as_ref().filter(|e| e.invalid);
            field_error(&self.code, join.map(|e| e.text.as_str()), cx);
            cx.notify();
            return;
        };
        if let Some(said) = said {
            self.session.update(cx, |s, cx| s.announce(said, false, cx));
        }
        if let Some(workspace) = opened {
            cx.emit(NewWorkspaceEvent::Opened(workspace));
        }
        cx.notify();
    }

    /// A failure that isn't a rule broken (that one is beside its field), with Try again when
    /// it may help.
    fn failure(
        &self,
        id: &'static str,
        failure: Option<&Failure>,
        focus: &FocusHandle,
        retry: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let failure = failure.filter(|f| !f.invalid)?;
        let error = inline_error(id, failure.text.clone()).focusable(focus);
        let error = if failure.retry {
            error.on_retry(cx.listener(move |v, _, _, cx| retry(v, cx)))
        } else {
            error
        };
        Some(error.into_any_element())
    }

    /// The create part, as the server's policy allows.
    fn create_part(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.model.model().access {
            CreateAccess::Checking => {
                a11y::text("new-workspace-checking", create::CHECKING).into_any_element()
            }
            CreateAccess::Denied => {
                callout("new-workspace-denied", Tone::Info, create::ADMINS_ONLY).into_any_element()
            }
            CreateAccess::Unknown(why) => inline_error("new-workspace-check-failed", why.clone())
                .focusable(&self.retry)
                .on_retry(cx.listener(|v, _, _, cx| v.ask_policy(cx)))
                .into_any_element(),
            CreateAccess::Allowed => {
                let this = cx.weak_entity();
                let kinds = KINDS
                    .iter()
                    .fold(radio_group("new-workspace-kind", KIND), |group, kind| {
                        group.child(radio(kind.label()))
                    })
                    .horizontal(true)
                    .chosen(Some(self.create.kind_index()))
                    .on_change(move |index, _, cx| {
                        this.update(cx, |v, cx| {
                            v.create.choose_kind(index);
                            cx.notify();
                        })
                        .ok();
                    });
                let failure = self.failure(
                    "new-workspace-create-failed",
                    self.create.error.as_ref(),
                    &self.create_retry,
                    Self::create,
                    cx,
                );
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s4)
                    .child(FormField::text("new-workspace-name", &self.name))
                    .child(
                        FormField::choice("new-workspace-kind-field", kinds)
                            .hint(kind_hint(self.create.kind())),
                    )
                    .child(
                        button("new-workspace-create", CREATE)
                            .variant(ButtonStyle::Primary)
                            .focusable(&self.create_button)
                            .loading(self.create.is_creating())
                            .on_click(cx.listener(|v, _, _, cx| v.create(cx))),
                    )
                    .children(failure)
                    .into_any_element()
            }
        }
    }
}

impl Render for NewWorkspaceScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(NEW_WORKSPACE_VIEW, cx);
        let create = self.create_part(cx);
        if self.create_only {
            return div().id("new-workspace").child(create).into_any_element();
        }
        if let Some(join_view) = self.join_view.clone() {
            let join = section("new-workspace-join", create::JOIN_TITLE).child(join_view);
            return div()
                .id("new-workspace")
                .size_full()
                .child(
                    page_body("new-workspace-page")
                        .kind(PageKind::Onboarding)
                        .child(create)
                        .child(join),
                )
                .into_any_element();
        }
        let failure = self.failure(
            "new-workspace-join-failed",
            self.join.error.as_ref(),
            &self.join_retry,
            Self::join,
            cx,
        );
        let join = section("new-workspace-join", create::JOIN_TITLE)
            .child(FormField::text("new-workspace-code", &self.code))
            .child(
                button("new-workspace-join-button", create::JOIN)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.join_button)
                    .loading(self.join.is_joining())
                    .on_click(cx.listener(|v, _, _, cx| v.join(cx))),
            )
            .children(failure);
        div()
            .id("new-workspace")
            .size_full()
            .child(
                page_body("new-workspace-page")
                    .kind(PageKind::Onboarding)
                    .child(create)
                    .child(join),
            )
            .into_any_element()
    }
}
