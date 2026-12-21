//! Join by invite (docs/04 §9.11: an onboarding page, a card with the workspace, buttons): the
//! link or code, checked as it is typed; Continue (or Enter) asks the server what it leads to
//! (no session needed); the preview says the workspace, who invited you, how many members and
//! until when; Accept invite joins (S12's join), or, signed out, asks for an account first and
//! the app comes back to join once the browser has signed the person in. Not now (or Esc) is a
//! step back. The drawing is [`crate::join_view`]'s.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable as _, Subscription, Task};
use kizuna_client_view::onboarding::LinkOpened;
use kizuna_client_view::onboarding::invite::{
    self, Accept, FIELD, InviteCard, JoinInvite, LOOKING_UP,
};
use kizuna_client_view::onboarding::link::{elsewhere, waited};
use kizuna_session::invites::EMPTY;
use kizuna_session::{BackendError, CommandId, Reply, Session, SessionEvent, WorkspaceId};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::prelude::*;

use crate::clock::Clock;

/// How the person gets an account to join with (the browser flows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    SignIn,
    CreateAccount,
}

/// What the screen asks of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinEvent {
    /// Joined: open it.
    Opened(WorkspaceId),
    /// Signed out, the invite accepted: sign in (or create an account) through the browser,
    /// then join `card` ([`JoinScreen::joining`]).
    Account { way: Way, card: InviteCard },
    /// Signed out, before any invite: "Already have an account? Sign in".
    SignIn,
    /// A step back from the first step (Not now, Esc): where the screen was opened from.
    Back,
}

/// The join screen, on its own page (signed out, from the sign-in) or inside the first run.
pub struct JoinScreen {
    pub(crate) session: Entity<Session>,
    pub(crate) model: JoinInvite,
    pub(crate) field: Entity<TextField>,
    /// Inside another page (the first run): no page, no headline of its own.
    pub(crate) embedded: bool,
    /// The invite card's heading level: 2, or 3 under a host's section heading.
    pub(crate) card_level: usize,
    /// The step changed: its first control takes the keys as it is drawn.
    pub(crate) refocus: bool,
    pub(crate) focus: Stops,
    /// An invite link that came while a join was on its way: opened once the join fails, or
    /// said once it succeeds (the screen goes then).
    held: Option<LinkOpened>,
    _looking_up: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// The screen's Tab stops.
pub(crate) struct Stops {
    pub look_up: FocusHandle,
    pub accept: FocusHandle,
    pub not_now: FocusHandle,
    pub create: FocusHandle,
    pub sign_in: FocusHandle,
    pub have_account: FocusHandle,
    pub retry: FocusHandle,
}

impl EventEmitter<JoinEvent> for JoinScreen {}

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

impl JoinScreen {
    /// At its first step: the link or code (`embedded`: inside the first run's page).
    pub fn new(session: Entity<Session>, embedded: bool, cx: &mut Context<Self>) -> Self {
        Self::at(session, JoinInvite::default(), embedded, cx)
    }

    /// Joining `card` at once (it was accepted before signing in): the join goes now.
    pub fn joining(session: Entity<Session>, card: InviteCard, cx: &mut Context<Self>) -> Self {
        let mut screen = Self::at(session, JoinInvite::with(card), false, cx);
        screen.accept(cx);
        screen
    }

    fn at(
        session: Entity<Session>,
        model: JoinInvite,
        embedded: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let field = TextField::single_line(FIELD, cx);
            field
                .editor()
                .update(cx, |e, cx| e.set_hint(Some(EMPTY.into()), cx));
            field
        });
        let editor = field.read(cx).editor().clone();
        let subscriptions = vec![
            cx.subscribe(&editor, |v, _, event: &TextEditorEvent, cx| match event {
                TextEditorEvent::Submit => v.look_up(cx),
                TextEditorEvent::Changed => {
                    // Wrong whatever comes next: said as it is typed.
                    let wrong = JoinInvite::check(&typed(&v.field, cx));
                    if v.model.error.as_ref().is_none_or(|e| e.invalid) {
                        v.model.error = wrong.map(kizuna_client_view::workspaces::Failure::invalid);
                    }
                    field_error(&v.field, wrong, cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&session, |v, _, event: &SessionEvent, cx| {
                if let SessionEvent::Reply(id, result) = event {
                    v.answered(*id, result, cx);
                }
            }),
        ];
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            session,
            model,
            field,
            embedded,
            card_level: 2,
            refocus: false,
            focus: Stops {
                look_up: stop(cx),
                accept: stop(cx),
                not_now: stop(cx),
                create: stop(cx),
                sign_in: stop(cx),
                have_account: stop(cx),
                retry: stop(cx),
            },
            held: None,
            _looking_up: None,
            _subscriptions: subscriptions,
        }
    }

    /// The model (tests).
    #[must_use]
    pub const fn model(&self) -> &JoinInvite {
        &self.model
    }

    /// Where keys start in this step.
    #[must_use]
    pub fn first_focus(&self, cx: &App) -> FocusHandle {
        use kizuna_client_view::onboarding::JoinPhase;
        match self.model.phase() {
            JoinPhase::Enter => self.field.focus_handle(cx),
            JoinPhase::Preview => self.focus.accept.clone(),
            JoinPhase::Account => self.focus.create.clone(),
        }
    }

    pub(crate) fn announce(&self, text: impl Into<SharedString>, urgent: bool, cx: &mut App) {
        let text = text.into();
        self.session
            .update(cx, |s, cx| s.announce(text, urgent, cx));
    }

    /// The step changed: keys go to its first control once it is drawn.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.refocus = true;
        cx.notify();
    }

    /// An invite link opened from outside the app (G78): back to the first step, the code in
    /// the field and looked up at once; or, for another server's invite, why it can't be. While
    /// a join is on its way the link waits for its answer.
    pub fn open_link(&mut self, link: LinkOpened, cx: &mut Context<Self>) {
        if self.model.is_joining() {
            self.held = Some(link);
            return;
        }
        while self.model.back() {}
        let editor = self.field.read(cx).editor().clone();
        let text = match &link {
            LinkOpened::Invite { shown_code } => shown_code.clone(),
            LinkOpened::Elsewhere { .. } => String::new(),
        };
        editor.update(cx, |e, cx| {
            e.update_editor(cx, |e| {
                e.clear();
                if !text.is_empty() {
                    e.insert_text(&text);
                }
            });
        });
        match link {
            LinkOpened::Invite { .. } => self.look_up(cx),
            LinkOpened::Elsewhere { theirs, ours } => {
                let said = elsewhere(&theirs, &ours);
                self.model.elsewhere(said.clone());
                field_error(&self.field, None, cx);
                self.announce(said, true, cx);
            }
        }
        self.moved(cx);
    }

    /// Inside a host's section ("Create a workspace"'s "Join with an invite"): the invite card's
    /// heading goes a level down, under the section's.
    pub fn set_under_section(&mut self) {
        self.card_level = 3;
    }

    /// Continue, or Enter in the field: asks the server about the code.
    pub(crate) fn look_up(&mut self, cx: &mut Context<Self>) {
        let raw = typed(&self.field, cx);
        let Some(code) = self.model.look_up(&raw) else {
            let invalid = self.model.error.as_ref().filter(|e| e.invalid);
            field_error(&self.field, invalid.map(|e| e.text.as_str()), cx);
            cx.notify();
            return;
        };
        field_error(&self.field, None, cx);
        self.announce(LOOKING_UP, false, cx);
        let asking = self.session.read(cx).preview_invite(code.clone(), cx);
        self._looking_up = Some(cx.spawn(async move |this, cx| {
            let answer = asking.await;
            this.update(cx, |v, cx| {
                let raw = typed(&v.field, cx);
                let now_ms = Clock::of(cx).now_ms();
                if v.model.found(&code, answer, &raw, now_ms) {
                    v.shown(cx);
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// The preview's answer is in: the invite, or why not.
    fn shown(&mut self, cx: &mut Context<Self>) {
        self._looking_up = None;
        if let Some(card) = self.model.card() {
            self.announce(invite::shown(card), false, cx);
            // Keys move to Accept invite as it is drawn.
            self.moved(cx);
        } else if let Some(error) = self.model.error.clone() {
            let beside = error.invalid.then_some(error.text.as_str());
            field_error(&self.field, beside, cx);
            self.announce(error.text, true, cx);
        }
        cx.notify();
    }

    /// Accept invite: joins (signed in), or asks for an account first.
    pub(crate) fn accept(&mut self, cx: &mut Context<Self>) {
        let signed_in = self.session.read(cx).account().is_some();
        match self.model.accept(signed_in) {
            Accept::Send(intent) => {
                let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
                self.model.sent(&outcome);
                if self.model.is_joining()
                    && let Some(card) = self.model.card()
                {
                    self.announce(invite::joining(&card.workspace), false, cx);
                }
            }
            Accept::NeedsAccount => {
                if let Some(card) = self.model.card() {
                    let said = format!(
                        "To join {}, sign in or create an account in your browser.",
                        card.workspace
                    );
                    self.announce(said, false, cx);
                }
                self.moved(cx);
            }
            Accept::Nothing => {}
        }
        cx.notify();
    }

    /// Create an account or Sign in, for the accepted invite.
    pub(crate) fn account(&mut self, way: Way, cx: &mut Context<Self>) {
        if let Some(card) = self.model.card().cloned() {
            cx.emit(JoinEvent::Account { way, card });
        }
    }

    /// The server answered command `id`: the workspace joined opens; a failure shows.
    fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        if !self.model.waits_for(id) {
            return;
        }
        match self.model.answered(id, result) {
            Some((workspace, name)) => {
                let mut said = kizuna_client_view::workspaces::create::joined(&name);
                if let Some(link) = self.held.take() {
                    // The screen goes now: the link that waited is said, not dropped.
                    said = format!("{said} {}", waited(&link));
                }
                self.announce(said, false, cx);
                cx.emit(JoinEvent::Opened(workspace));
            }
            None => {
                if let Some(error) = self.model.error.clone() {
                    self.announce(error.text, true, cx);
                }
                if let Some(link) = self.held.take() {
                    self.open_link(link, cx);
                }
            }
        }
        cx.notify();
    }

    /// Not now, or Esc: a step back, or out.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.model.back() {
            self.moved(cx);
        } else {
            cx.emit(JoinEvent::Back);
        }
    }
}
