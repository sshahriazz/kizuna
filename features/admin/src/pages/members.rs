//! Members (slices 10.1 and 10.4; the sample's `admin.members`): everyone, found by name, a
//! page at a time (Load more). The title and the search stay at the top; the list fills the
//! page's height and scrolls; the chosen member's Roles (a menu of boxes: choosing one gives or
//! takes it at once), Time out (or End timeout), Kick and Ban sit in an action bar pinned at the
//! page's foot, naming them, as in the sample. What the person can't do is disabled, saying
//! why; a change that fails says so just above the bar.
//!
//! The search waits for a pause in the typing (`delay-search`) and keeps the members shown
//! until the new ones come ([`Finder`]). A kick or a ban takes the member off the list in
//! place, says so, and the next member is chosen with focus on the list (v1).
//!
//! **Keys** (v1's): ↓ in the search goes into the list; ↑ ↓ Home End Page Up Page Down choose a
//! member (the bar follows); Enter on one goes to its Roles.

use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, FocusHandle, ScrollHandle, Subscription, Task};
use kizuna_client_core::backend::{PersonId, RoleId, WorkspaceId};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::members::{MembersArgs, MembersModel};
use kizuna_client_view::admin::words as w;
use kizuna_session::{CommandId, Feed, Intent, Session};
use kizuna_ui_kit::focus::RovingList;
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{Dialog, Slot, TriggerBounds};

use super::finder::Finder;
use super::form::Asking;
use super::{Changes, ask, minutes, now};
use crate::Clock;

/// Where the action bar's changes say their failure (above the bar).
pub(super) const ACTIONS: &str = "member-actions";

/// The members page.
pub(crate) struct MembersPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<MembersModel>,
    pub(super) finder: Finder,
    pub(super) rows: Entity<RovingList>,
    /// The list's scroll: the keyboard's row is kept in view.
    pub(super) scroll: ScrollHandle,
    /// The row focus was on when the list was last drawn.
    pub(super) row_seen: Option<usize>,
    pub(super) changes: Changes,
    pub(super) asking: Asking,
    pub(super) dialog: Slot<Dialog>,
    /// The Roles menu, and where its button is.
    pub(super) menu: Slot<Menu>,
    pub(super) roles_at: TriggerBounds,
    /// A kick or ban on its way, whom, and what to say once it is done (they leave the list).
    pub(super) removing: Option<(CommandId, PersonId, String)>,
    /// Focus goes to the chosen row on the next frame (after a kick or ban).
    pub(super) focus_chosen: bool,
    /// A change of the chosen member's roles on its way: the menu waits for it (each sends
    /// the whole set, so a second change must start from the first one's answer).
    pub(super) roles_sending: Option<CommandId>,
    /// An End timeout on its way: its button waits for it.
    pub(super) ending: Option<CommandId>,
    pub(super) stops: Stops,
    pub(super) root: FocusHandle,
    _subs: Vec<Subscription>,
    _minutes: Task<()>,
}

/// The page's Tab stops.
pub(super) struct Stops {
    pub(super) more: FocusHandle,
    pub(super) retry: FocusHandle,
    pub(super) roles: FocusHandle,
    pub(super) timeout: FocusHandle,
    pub(super) kick: FocusHandle,
    pub(super) ban: FocusHandle,
}

pub(super) fn feed(page: &mut MembersPage) -> &mut Feed<MembersModel> {
    &mut page.feed
}

impl MembersPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let finder = Finder::new(workspace, w::FIND_MEMBER, cx);
        let (now_ms, calendar) = now(cx);
        let args = MembersArgs {
            pages: Arc::new(finder.shown().clone()),
            selected: None,
            calendar,
            now_ms,
        };
        let typed = finder.watch(
            cx,
            |page: &mut Self| Some(&mut page.finder),
            |page: &mut Self, cx| page.find(false, cx),
        );
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if page.finder.heard(event, cx) {
                page.changed(cx);
            }
            if let Some((id, ok)) = page.changes.heard(event) {
                page.answered(id, ok, cx);
            }
        });
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let roles = stop(cx);
        let mut page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            finder,
            rows: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            scroll: ScrollHandle::new(),
            row_seen: None,
            changes: Changes::default(),
            asking: Asking::default(),
            dialog: Slot::new(&root),
            menu: Slot::new(&roles),
            roles_at: TriggerBounds::new(),
            removing: None,
            focus_chosen: false,
            roles_sending: None,
            ending: None,
            stops: Stops {
                more: stop(cx),
                retry: stop(cx),
                roles,
                timeout: stop(cx),
                kick: stop(cx),
                ban: stop(cx),
            },
            root,
            _subs: vec![typed, replies],
            _minutes: minutes(cx, Self::tick),
        };
        // The roles to offer and where the person stands, what they may do.
        for intent in [
            AccessIntent::FetchRoles { workspace },
            AccessIntent::FetchPermissions { workspace },
        ] {
            let _ = ask(&page.session, Intent::Access(intent), cx);
        }
        page.find(true, cx);
        page
    }

    /// One of our changes was answered.
    fn answered(&mut self, id: CommandId, ok: bool, cx: &mut Context<Self>) {
        if self.roles_sending == Some(id) {
            self.roles_sending = None;
        }
        if self.ending == Some(id) {
            self.ending = None;
        }
        let failure = self.changes.failure.clone();
        self.asking.answered(id, ok, failure, &self.dialog, cx);
        if let Some((_, person, said)) = self.removing.take_if(|(sent, ..)| *sent == id) {
            // Gone from the workspace: off the list in place (its place and the rest kept),
            // said, and the member after them chosen, focus on the list (v1).
            let at = self
                .finder
                .members()
                .iter()
                .position(|m| m.person == person);
            if ok && self.finder.left(person) {
                let members = self.finder.members();
                let next = at
                    .and_then(|at| members.get(at).or_else(|| members.last()))
                    .map(|m| m.person);
                let mut args = self.feed.memo().args().clone();
                args.selected = next;
                args.pages = Arc::new(self.finder.shown().clone());
                self.feed.set_args(args, feed, cx);
                self.focus_chosen = true;
            }
            if ok {
                self.session.update(cx, |s, cx| s.announce(said, false, cx));
            }
        }
        cx.notify();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        let mut args = self.feed.memo().args().clone();
        (args.now_ms, args.calendar) = (now_ms, calendar);
        self.feed.set_args(args, feed, cx);
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    pub(super) fn find(&mut self, again: bool, cx: &mut Context<Self>) {
        let session = self.session.clone();
        if self.finder.find(&session, again, cx) {
            self.changed(cx);
        }
    }

    pub(super) fn load_more(&mut self, cx: &mut Context<Self>) {
        let session = self.session.clone();
        self.finder.more(&session, cx);
        self.changed(cx);
    }

    /// The pages shown changed: the model is built again from them.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.pages = Arc::new(self.finder.shown().clone());
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    pub(super) fn select(&mut self, person: PersonId, cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        args.selected = Some(person);
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// Role `role` given (`on`) or taken from the chosen member: the whole set sent, the
    /// others as they are now, each with its end, lapsed ones left out.
    pub(super) fn toggle_role(&mut self, role: RoleId, on: bool, cx: &mut Context<Self>) {
        let Some(chosen) = self.feed.model().chosen.clone() else {
            return;
        };
        let locked = chosen.roles.iter().any(|r| r.id == role && r.locked);
        if self.roles_sending.is_some() || !chosen.may_roles.yes || locked {
            return;
        }
        let workspace = self.workspace();
        // The exact time, not the page's minute: a role lapsed by now is refused whole.
        let roles = chosen.roles_with(role, on, Clock::current(cx).now_ms());
        let intent = Intent::Access(AccessIntent::SetMemberRoles {
            workspace,
            person: chosen.person,
            roles,
        });
        self.roles_sending = self.changes.send_at(ACTIONS, &self.session, intent, cx);
        cx.notify();
    }

    pub(super) fn end_timeout(&mut self, person: PersonId, cx: &mut Context<Self>) {
        if self.ending.is_some() {
            return;
        }
        let workspace = self.workspace();
        let intent = Intent::Access(AccessIntent::EndTimeout { workspace, person });
        self.ending = self.changes.send_at(ACTIONS, &self.session, intent, cx);
        cx.notify();
    }
}
