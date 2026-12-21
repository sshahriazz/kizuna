//! Invites received (G27; `kizuna_client_view::inbox::invites`): the Inbox's row while any
//! invite waits ("Mei Chen invited you to Tea Circle", View invites), and the list it opens in
//! a wide dialog (docs/04 §10.4 "pickers, invites"): each invite as a card (the workspace's
//! tile, name and kind, who invited you, its members and expiry), then Accept and Decline.
//!
//! **Keys.** View invites is a Tab stop in the Inbox's toolbar order; in the dialog Tab walks
//! each card's Accept and Decline, Esc (or ×) closes it and focus goes back to View invites.
//! **States.** Each button waits on its own card (a loader in it, the other one still there
//! but sending nothing); a failure shows under its card, with Try again when it may help. The
//! list loading, failed (Try again) and empty each say so; an Accept answered without the
//! workspace joined says so under its card. Accepting joins: the dialog closes and the
//! workspace opens ([`crate::InboxEvent::Joined`]); declining takes the card away and keys go
//! to the next card's Accept (the one before it for the last), or to the dialog's × when none
//! is left.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window, div,
};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::inbox::invites::{
    ACCEPT, Act, Answered, DECLINE, EMPTY, InviteActions, InviteRow, InvitesArgs, InvitesModel,
    LOAD_FAILED, LOADING, TITLE, after_decline, declined,
};
use kizuna_client_view::workspaces::create::joined;
use kizuna_session::{Feed, Intent, Session, SessionEvent, WorkspaceId};
use kizuna_ui_kit::avatar::{Person, TileKind, rail_tile};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, skeleton};
use kizuna_ui_kit::text::{muted, secondary};

use crate::clock::Clock;
use crate::settings::SlotOf;

/// What the list asks of its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitesEvent {
    /// Joined: close the list and open the workspace.
    Joined(WorkspaceId),
}

/// A card's two buttons.
struct Buttons {
    accept: FocusHandle,
    decline: FocusHandle,
}

/// The list in the dialog: its own view, so an answer redraws it and not the Inbox.
pub struct InvitesList {
    session: Entity<Session>,
    feed: Feed<InvitesModel>,
    acts: InviteActions,
    /// Each card's buttons, by code (focus stays on a card as others go).
    buttons: Vec<(String, Buttons)>,
    retry: FocusHandle,
    /// Each decline on its way, with the card keys go to once it is answered.
    declining: Vec<(String, Option<String>)>,
    /// The dialog's ×: keys go there when the last card is declined.
    close: Option<FocusHandle>,
    /// Takes the keys as the list is next drawn.
    focus_wanted: Option<FocusHandle>,
    _replies: Subscription,
}

impl EventEmitter<InvitesEvent> for InvitesList {}

fn feed(list: &mut InvitesList) -> &mut Feed<InvitesModel> {
    &mut list.feed
}

/// Asks for the invites unless someone has since signing in (the store fetches them again on
/// every reconnect from then on).
pub(crate) fn want(session: &Entity<Session>, cx: &mut App) {
    let wanted = session.read(cx).invitations().wanted();
    if !wanted {
        session.update(cx, |s, cx| {
            s.handle(Intent::Directory(DirectoryIntent::FetchMyInvites), cx);
        });
    }
}

impl InvitesList {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let replies = cx.subscribe(&session, |list: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event
                && let Some(answer) = list.acts.answered(*id, result)
            {
                list.answered(answer, cx);
            }
        });
        let args = InvitesArgs {
            now_ms: Clock::current(cx).now_ms(),
        };
        want(&session, cx);
        Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            acts: InviteActions::default(),
            buttons: Vec::new(),
            retry: cx.focus_handle().tab_stop(true),
            declining: Vec::new(),
            close: None,
            focus_wanted: None,
            _replies: replies,
        }
    }

    /// The invites as last built (tests).
    #[must_use]
    pub fn model(&self) -> &InvitesModel {
        self.feed.model()
    }

    /// Where keys start: the first card's Accept (or nothing to press yet).
    fn first(&mut self, cx: &mut Context<Self>) -> Option<FocusHandle> {
        self.sync_buttons(cx);
        self.buttons.first().map(|(_, b)| b.accept.clone())
    }

    /// One pair of buttons per card, kept by code.
    fn sync_buttons(&mut self, cx: &mut Context<Self>) {
        let codes: Vec<String> = self
            .feed
            .model()
            .rows
            .iter()
            .map(|r| r.code.clone())
            .collect();
        self.buttons.retain(|(code, _)| codes.contains(code));
        for code in codes {
            if !self.buttons.iter().any(|(c, _)| *c == code) {
                let buttons = Buttons {
                    accept: cx.focus_handle().tab_stop(true),
                    decline: cx.focus_handle().tab_stop(true),
                };
                self.buttons.push((code, buttons));
            }
        }
    }

    /// Accept or Decline on `row`.
    fn act(&mut self, act: Act, row: &InviteRow, cx: &mut Context<Self>) {
        let Some(intent) = self.acts.intent(act, row) else {
            return;
        };
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        self.acts.sent(act, row, &outcome);
        if act == Act::Decline && self.acts.busy(&row.code).is_some() {
            let codes: Vec<String> = self.model().rows.iter().map(|r| r.code.clone()).collect();
            let next = after_decline(&codes, &row.code);
            self.declining.retain(|(code, _)| *code != row.code);
            self.declining.push((row.code.clone(), next));
        }
        cx.notify();
    }

    /// `code` was declined: keys go to the card chosen as it was sent if it is still there,
    /// else the first card left, else the dialog's ×.
    fn after_declined(&mut self, code: &str, cx: &mut Context<Self>) {
        let at = self.declining.iter().position(|(c, _)| c == code);
        let next = at.and_then(|at| self.declining.remove(at).1);
        let rows = &self.feed.model().rows;
        let left = |c: &String| *c != code && rows.iter().any(|r| r.code == *c);
        let target = next
            .filter(left)
            .or_else(|| rows.iter().map(|r| r.code.clone()).find(|c| left(c)));
        self.sync_buttons(cx);
        self.focus_wanted = match target {
            Some(target) => self
                .buttons
                .iter()
                .find(|(c, _)| *c == target)
                .map(|(_, b)| b.accept.clone()),
            None => self.close.clone(),
        };
    }

    fn answered(&mut self, answer: Answered, cx: &mut Context<Self>) {
        let said = match &answer {
            Answered::Joined(workspace, name) => {
                cx.emit(InvitesEvent::Joined(*workspace));
                Some(joined(name))
            }
            Answered::Declined { code, workspace } => {
                self.after_declined(code, cx);
                Some(declined(workspace))
            }
            Answered::Failed => None,
        };
        if let Some(said) = said {
            self.session.update(cx, |s, cx| s.announce(said, false, cx));
        }
        cx.notify();
    }

    /// One invite's card, its buttons, and its failure under it.
    fn row(&self, index: usize, row: &InviteRow, cx: &mut Context<Self>) -> AnyElement {
        let space = cx.theme().space;
        let Some((_, buttons)) = self.buttons.iter().find(|(c, _)| *c == row.code) else {
            return div().into_any_element();
        };
        let busy = self.acts.busy(&row.code);
        let tile = Person::new(&row.workspace_id.to_string(), row.workspace.clone());
        let about = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space.s1)
            .child(secondary(row.from.clone()).readable(("invite-from", index)))
            .child(muted(row.facts.clone()).readable(("invite-facts", index)));
        let (accept_row, decline_row) = (row.clone(), row.clone());
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(space.s2)
            .child(
                button(("invite-accept", index), ACCEPT)
                    .variant(ButtonStyle::Primary)
                    .focusable(&buttons.accept)
                    .loading(busy == Some(Act::Accept))
                    .on_click(cx.listener(move |v, _, _, cx| v.act(Act::Accept, &accept_row, cx))),
            )
            .child(
                button(("invite-decline", index), DECLINE)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&buttons.decline)
                    .loading(busy == Some(Act::Decline))
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.act(Act::Decline, &decline_row, cx)),
                    ),
            );
        let failure = self
            .acts
            .error(&row.code)
            .map(|f| inline_error(("invite-failed", index), f.text.clone()).into_any_element());
        let body = card(("invite-card", index), row.label.clone())
            .header(row.workspace.clone())
            .header_detail(row.kind)
            .level(3)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space.s3)
                    .child(
                        rail_tile(("invite-tile", index), TileKind::Workspace(tile)).decorative(),
                    )
                    .child(about),
            )
            .child(actions);
        div()
            .flex()
            .flex_col()
            .gap(space.s2)
            .child(body)
            .children(failure)
            .into_any_element()
    }
}

impl Render for InvitesList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_buttons(cx);
        if let Some(focus) = self.focus_wanted.take() {
            window.focus(&focus, cx);
        }
        let model = self.feed.model().clone();
        let gap = cx.theme().space.s3;
        let body: Vec<AnyElement> = if !model.rows.is_empty() {
            model
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| self.row(i, row, cx))
                .collect()
        } else if let Some(_error) = model.error.as_ref() {
            let session = self.session.clone();
            vec![
                inline_error("invites-load-failed", LOAD_FAILED)
                    .focusable(&self.retry)
                    .on_retry(move |_, _, cx| {
                        session.update(cx, |s, cx| {
                            s.handle(Intent::Directory(DirectoryIntent::FetchMyInvites), cx);
                        });
                    })
                    .into_any_element(),
            ]
        } else if !model.loaded {
            vec![skeleton("invites-loading", LOADING, SkeletonShape::Rows(2)).into_any_element()]
        } else {
            vec![empty_state("invites-empty", Icon::UserPlus, EMPTY).into_any_element()]
        };
        div()
            .id("invites-list")
            .role(Role::List)
            .aria_label(TITLE)
            .flex()
            .flex_col()
            .gap(gap)
            .children(body)
    }
}

/// Opens the invites in `owner`'s dialog slot (`slot` finds it); `joined` runs as one is
/// accepted (the dialog has closed).
pub fn open<V: 'static>(
    owner: &mut V,
    slot: SlotOf<V>,
    joined: impl Fn(&mut V, WorkspaceId, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let Some(session) = kizuna_session::session(cx) else {
        return;
    };
    let list = cx.new(|cx| InvitesList::new(session, cx));
    let opened = cx.subscribe_in(&list, window, move |owner, _, event, window, cx| {
        let InvitesEvent::Joined(workspace) = *event;
        slot(owner).close(window, cx);
        joined(owner, workspace, cx);
    });
    let first = list.update(cx, |list, cx| list.first(cx));
    let told = list.clone();
    let dialog = slot(owner).open(
        Kind::Dialog,
        slot,
        move |_, cx| {
            let body = list.clone();
            let dialog = Dialog::new(TITLE, cx)
                .size(DialogSize::Large)
                // The body keeps the list's subscription as long as the dialog lives.
                .body(move |_, _| {
                    let _ = &opened;
                    body.clone().into_any_element()
                });
            match &first {
                Some(first) => dialog.focus_first(first),
                None => dialog,
            }
        },
        window,
        cx,
    );
    let close = dialog.read(cx).last_resort();
    told.update(cx, |list, _| list.close = Some(close));
}
