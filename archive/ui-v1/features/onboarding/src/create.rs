//! Creating a workspace (slice 4.1): the first run's "Create a workspace",
//! also reached from the rail's **+**.
//!
//! - **Who may**: on a live server the form only shows once the server has
//!   said this person may create workspaces (`[directory]
//!   workspace_creation`); until then it says it is checking, and to
//!   someone who may not it says why ("Only admins…") instead of a form
//!   that would be refused. The server checks again on every create, so a
//!   role taken away meanwhile is refused with the same words.
//! - **Kind**: Team or Community (stored; nothing differs by kind yet).
//! - **Creating**: the name is checked as the server checks it; then
//!   "Creating…" until the server answers (no second create meanwhile).
//!   The new workspace opens on #general. Errors stay on the name field
//!   and are read out.
//! - In the simulation (no server) the workspace is made up, as before.

use gpui::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use kizuna_client_core::backend::{WorkspaceKind, workspace_name};
use kizuna_session::{BackendError, Reply, Session, SessionEvent};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, ROVING_ROW, RovingList, Step as Go};
use kizuna_ui_kit::segmented::{segment, segmented};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{SelectFirst, SelectLast, SelectNext, SelectPrev, Theme, form, text};

use crate::{Onboarding, OnboardingEvent, Step, set_error, text as field_text};

/// The kinds, in the order the form shows them.
pub(crate) const KINDS: [WorkspaceKind; 2] = [WorkspaceKind::Team, WorkspaceKind::Community];

/// What the person is told when the server won't let them create one.
pub const ADMINS_ONLY: &str =
    "Only admins can create workspaces on this server. Join one with an invite instead.";
/// While the server hasn't said yet.
pub const CHECKING: &str = "Checking whether you can create workspaces here…";

/// Whether the create form shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateAccess {
    /// The form.
    Allowed,
    /// The server hasn't said yet.
    Checking,
    /// The server said no.
    Denied,
    /// Asking failed (offline, the server down): why, and Try again.
    Unknown(SharedString),
}

/// The kind choice, named for tests ("option:Kind: Team").
pub(crate) fn kind_list(cx: &mut Context<Onboarding>) -> RovingList {
    let list = RovingList::new(KINDS.iter().map(|k| k.label().into()).collect(), true, cx);
    for (i, kind) in KINDS.iter().enumerate() {
        let name = format!("option:Kind: {}", kind.label());
        focus::name_with(&list.handle(i), move || name.clone(), cx);
    }
    list
}

/// Hears the server's answers (a live session only): creating a workspace
/// here, and joining one by invite ([`crate::join`]).
pub(crate) fn follow(
    session: &Entity<Session>,
    window: &mut Window,
    cx: &mut Context<Onboarding>,
) -> gpui::Subscription {
    cx.subscribe_in(session, window, |view, _, event: &SessionEvent, _, cx| {
        view.session_event(event, cx);
    })
}

impl Onboarding {
    /// Whether this person may create a workspace here now.
    #[must_use]
    pub fn create_access(&self, cx: &gpui::App) -> CreateAccess {
        let Some((session, _)) = &self.live else {
            return CreateAccess::Allowed;
        };
        let w = session.read(cx).workspaces();
        match (w.policy(), w.error()) {
            (Some(p), _) if p.may_create => CreateAccess::Allowed,
            (Some(_), _) => CreateAccess::Denied,
            (None, Some(why)) if !w.fetching() => CreateAccess::Unknown(why.to_owned().into()),
            (None, _) => CreateAccess::Checking,
        }
    }

    /// The kind chosen.
    #[must_use]
    pub fn kind(&self) -> WorkspaceKind {
        self.kind
    }

    /// A create is waiting for the server.
    #[must_use]
    pub fn creating(&self) -> bool {
        self.creating.is_some()
    }

    pub(crate) fn pick_kind(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(kind) = KINDS.get(i) {
            self.kind = *kind;
            cx.notify();
        }
    }

    fn step_kind(&mut self, go: Go, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.kind_list.go(go, window, cx);
        self.pick_kind(i, cx);
    }

    pub(crate) fn create_workspace(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        let name = match workspace_name(&field_text(&self.workspace_name, cx)) {
            Ok(name) => name,
            Err(why) => {
                set_error(&self.workspace_name, Some(why), cx);
                self.announce(why, true);
                cx.notify();
                return;
            }
        };
        set_error(&self.workspace_name, None, cx);
        let Some((session, _)) = self.live.clone() else {
            // The simulation: made up on the spot.
            cx.emit(OnboardingEvent::Done {
                workspace: name.into(),
                id: None,
            });
            return;
        };
        match self.create_access(cx) {
            CreateAccess::Allowed => {}
            // The form isn't shown then; Enter in a stale field does nothing.
            CreateAccess::Checking | CreateAccess::Denied | CreateAccess::Unknown(_) => return,
        }
        let kind = self.kind;
        let id = session.update(cx, |s, cx| s.create_workspace(name.clone(), kind, cx));
        self.creating = Some(id);
        self.announce(format!("Creating {name}…"), false);
        cx.notify();
    }

    /// Try again, after the workspace list couldn't be fetched.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        if let Some((session, _)) = &self.live {
            session.update(cx, |s, cx| s.refresh_workspaces(cx));
        }
        cx.notify();
    }

    pub(crate) fn session_event(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Reply(id, result) if self.creating == Some(*id) => {
                self.creating = None;
                match result {
                    Ok(Reply::WorkspaceCreated(w)) => {
                        self.announce(format!("Created {}.", w.name), false);
                        cx.emit(OnboardingEvent::Done {
                            workspace: w.name.clone().into(),
                            id: Some(w.id.clone().into()),
                        });
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let why = match e {
                            BackendError::RateLimited { .. } => {
                                "You're creating workspaces too fast. Try again in a moment."
                            }
                            BackendError::Server(why) => why.as_str(),
                        };
                        set_error(&self.workspace_name, Some(why), cx);
                        self.announce(why.to_owned(), true);
                    }
                }
                cx.notify();
            }
            SessionEvent::Reply(id, result) if self.accepting == Some(*id) => {
                self.invite_accepted(result, cx);
            }
            SessionEvent::Workspaces => {
                // Signed in on a device for the first time: someone already
                // in a workspace goes straight to it.
                if let Some(first) = self.existing_workspace(cx) {
                    cx.emit(first);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Where the first run goes instead, when the person is already in a
    /// workspace (not when adding one from the shell, or mid-create).
    fn existing_workspace(&self, cx: &gpui::App) -> Option<OnboardingEvent> {
        if self.adding || self.step != Step::FirstRun || self.creating.is_some() {
            return None;
        }
        let (session, _) = self.live.as_ref()?;
        let first = session.read(cx).workspaces().list().first()?.clone();
        Some(OnboardingEvent::Done {
            workspace: first.name.into(),
            id: Some(first.id.into()),
        })
    }

    /// The "Create a workspace" section's body, as the server allows.
    pub(crate) fn create_form(
        &mut self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        match self.create_access(cx) {
            CreateAccess::Denied => {
                vec![
                    text::readable("create-denied", ADMINS_ONLY, text::muted, theme)
                        .into_any_element(),
                ]
            }
            CreateAccess::Checking => {
                vec![
                    text::readable("create-checking", CHECKING, text::muted, theme)
                        .into_any_element(),
                ]
            }
            CreateAccess::Unknown(why) => vec![
                text::readable(
                    "create-unknown",
                    format!("Couldn't check whether you can create workspaces: {why}"),
                    text::muted,
                    theme,
                )
                .into_any_element(),
                button(
                    "create-ask-again",
                    "Try again",
                    ButtonStyle::Secondary,
                    &self.create_button,
                    theme,
                )
                .on_click(cx.listener(|view, _, _, cx| view.ask_again(cx)))
                .into_any_element(),
            ],
            CreateAccess::Allowed => {
                let creating = self.creating.is_some();
                vec![
                    form::field("Name", self.workspace_name.clone(), theme).into_any_element(),
                    self.kind_choice(theme, cx).into_any_element(),
                    button(
                        "create-workspace",
                        if creating {
                            "Creating…"
                        } else {
                            "Create workspace"
                        },
                        ButtonStyle::Primary,
                        &self.create_button,
                        theme,
                    )
                    .loading(creating)
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.create_workspace(window, cx);
                    }))
                    .into_any_element(),
                ]
            }
        }
    }

    fn kind_choice(&mut self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = KINDS.iter().position(|k| *k == self.kind).unwrap_or(0);
        self.kind_list.select(chosen);
        let n = KINDS.len();
        let segments: Vec<_> = KINDS
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                segment(("kind", i), kind.label(), i == chosen)
                    .debug_selector(move || format!("kind-{i}"))
                    .focusable(&self.kind_list.handle(i))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(n)
                    .on_click(cx.listener(move |v, _, _, cx| v.pick_kind(i, cx)))
                    .child(kind.label())
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .child(text::readable("kind-label", "Kind", text::muted, theme))
            .child(
                segmented("kind-choice", "Kind", theme)
                    .key_context(ROVING_ROW)
                    .on_action(cx.listener(|v, _: &SelectNext, w, cx| v.step_kind(Go::Next, w, cx)))
                    .on_action(cx.listener(|v, _: &SelectPrev, w, cx| v.step_kind(Go::Prev, w, cx)))
                    .on_action(
                        cx.listener(|v, _: &SelectFirst, w, cx| v.step_kind(Go::First, w, cx)),
                    )
                    .on_action(cx.listener(|v, _: &SelectLast, w, cx| v.step_kind(Go::Last, w, cx)))
                    .children(segments),
            )
    }
}
