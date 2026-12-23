//! Who the `@` picker offers (G42), found by the composer's view model
//! (`kizuna_client_view::composer::mentions`) and handed to the editor as its chips: the people
//! writing here, the workspace's members, the roles you may mention, @here and @channel; in a
//! DM its people.
//!
//! The members are the server's to find ([`MemberSearch`]): what is typed after `@` asks for a
//! page of them once the typing pauses (`delay-search`), one request at a time and none for what
//! is known already, so a name typed in a workspace of 50,000 people makes one. The list shows
//! whoever is known here at once and takes the answer in as it comes; with no one to pick yet,
//! Enter waits for it. A search that failed is let rest before the next. Offline nothing is
//! asked, and the list says so if no one matches. The workspace's roles are asked for once.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Context, Entity, SharedString, Task, WeakEntity};
use kizuna_client_core::backend::{BackendError, Reply};
use kizuna_client_engine::{AccessIntent, DirectoryIntent};
use kizuna_client_view::composer::members::{MemberSearch, REST};
use kizuna_client_view::composer::mentions::{self, Who};
use kizuna_rich_text::Mention;
use kizuna_session::{ChannelId, CommandId, Intent, Outcome, Session, WorkspaceId};
use kizuna_ui_kit::form::Debounce;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};

use crate::view::ComposerView;

/// What the picker knows, shared by the composer (which asks) and the editor's source (which
/// answers).
#[derive(Default)]
pub(crate) struct Looking {
    members: MemberSearch,
    /// The conversation written in.
    place: Option<(Option<WorkspaceId>, ChannelId)>,
    /// The workspace whose roles were asked for, and as which command while on its way.
    roles: Option<(WorkspaceId, Option<CommandId>)>,
    /// The pause in the typing the next search waits for.
    pause: Debounce,
    /// The rest after one that failed.
    rest: Option<Task<()>>,
    /// The name at the caret as it was last looked for.
    looked_for: Option<String>,
}

/// The editor's source of people to mention.
pub(crate) struct People {
    session: WeakEntity<Session>,
    looking: Rc<RefCell<Looking>>,
}

impl People {
    pub(crate) fn new(session: &Entity<Session>, looking: &Rc<RefCell<Looking>>) -> Self {
        Self {
            session: session.downgrade(),
            looking: Rc::clone(looking),
        }
    }
}

impl MentionSource for People {
    fn search(&self, query: &str, cx: &App) -> Vec<MentionOption> {
        let looking = self.looking.borrow();
        let (Some(session), Some((workspace, channel))) = (self.session.upgrade(), looking.place)
        else {
            return Vec::new();
        };
        let engine = session.read(cx).engine();
        mentions::find(engine, workspace, channel, query, &looking.members)
            .into_iter()
            .map(|found| MentionOption {
                mention: match found.who {
                    Who::Person(id) => Mention::user(id.to_string(), found.name),
                    Who::Role(id) => Mention::role(id.to_string(), found.name),
                    Who::Here => Mention::here(),
                    Who::Everyone => Mention::everyone(),
                },
                detail: (!found.detail.is_empty()).then(|| SharedString::from(found.detail)),
            })
            .collect()
    }

    fn nothing(&self, query: &str, cx: &App) -> Option<SharedString> {
        let looking = self.looking.borrow();
        let (workspace, _) = looking.place?;
        let session = self.session.upgrade()?;
        mentions::nothing(
            session.read(cx).engine(),
            workspace,
            query,
            &looking.members,
            session.read(cx).now(cx),
        )
        .map(SharedString::new_static)
    }

    fn searching(&self, query: &str, cx: &App) -> bool {
        let looking = self.looking.borrow();
        let (Some(session), Some((workspace, _))) = (self.session.upgrade(), looking.place) else {
            return false;
        };
        let session = session.read(cx);
        let now = session.now(cx);
        let pausing = looking.pause.waiting();
        mentions::searching(
            session.engine(),
            workspace,
            query,
            &looking.members,
            pausing,
            now,
        )
    }
}

impl ComposerView {
    /// It writes in `place` now.
    pub(crate) fn look_in(&self, place: Option<(Option<WorkspaceId>, ChannelId)>) {
        self.looking.borrow_mut().place = place;
    }

    /// The text changed: while a mention is being typed, the server is asked for the members it
    /// may name as the typing pauses and, once, for the workspace's roles.
    pub(crate) fn look_for_members(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.args().and_then(|a| a.workspace) else {
            return;
        };
        let connected = self.session.read(cx).engine().status().is_connected();
        let typed = self.editor.read(cx).mention_query();
        let looks = connected && typed.is_some();
        self.looking.borrow_mut().looked_for = typed;
        if !looks {
            self.looking.borrow_mut().pause.cancel();
            return;
        }
        self.ask_roles(workspace, cx);
        (self.looking.borrow_mut().pause).restart(cx, Self::ask_members);
    }

    /// The editor drew or moved: a caret moved within a name, or into one, looks for what is
    /// before it now, as typing does.
    pub(crate) fn look_where_the_caret_is(&mut self, cx: &mut Context<Self>) {
        if self.editor.read(cx).mention_query() != self.looking.borrow().looked_for {
            self.look_for_members(cx);
        }
    }

    /// Asks the server for the members the mention being typed may name, unless that is known,
    /// or something is on its way (then it is asked as that is answered).
    fn ask_members(&mut self, cx: &mut Context<Self>) {
        let (Some(workspace), Some(typed)) = (
            self.args().and_then(|a| a.workspace),
            self.editor.read(cx).mention_query(),
        ) else {
            return;
        };
        let session = self.session.read(cx);
        if !session.engine().status().is_connected() {
            return;
        }
        let now = session.now(cx);
        let ask = (self.looking.borrow_mut().members).typed(workspace, &typed, now);
        let Some(query) = ask else {
            return;
        };
        let fetch = Intent::Directory(DirectoryIntent::FetchMembers { query });
        if let Outcome::Sent(id) = self.intent(fetch, cx) {
            self.looking.borrow_mut().members.sent(id, &typed, now);
        }
    }

    /// The last search failed: once [`REST`] has passed, what is typed then is asked, if it is
    /// something else.
    fn ask_after_a_rest(&mut self, cx: &mut Context<Self>) {
        let rest = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(REST).await;
            let _ = view.update(cx, |view, cx| {
                if !view.pausing() {
                    view.ask_members(cx);
                    view.editor.update(cx, |e, cx| e.refresh_mentions(cx));
                }
            });
        });
        self.looking.borrow_mut().rest = Some(rest);
    }

    /// Whether a search waits for a pause in the typing.
    fn pausing(&self) -> bool {
        self.looking.borrow().pause.waiting()
    }

    fn ask_roles(&mut self, workspace: WorkspaceId, cx: &mut Context<Self>) {
        let known = self
            .session
            .read(cx)
            .engine()
            .access()
            .roles(workspace)
            .is_some();
        let asked = self.looking.borrow().roles.map(|(ws, _)| ws) == Some(workspace);
        if known || asked {
            return;
        }
        let fetch = Intent::Access(AccessIntent::FetchRoles { workspace });
        let id = match self.intent(fetch, cx) {
            Outcome::Sent(id) => Some(id),
            _ => None,
        };
        self.looking.borrow_mut().roles = Some((workspace, id));
    }

    /// The server answered command `id`: if it was one of these, an open `@` list takes it in,
    /// and what was typed meanwhile is asked.
    pub(crate) fn members_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        let now = self.session.read(cx).now(cx);
        let members = {
            let mut looking = self.looking.borrow_mut();
            let roles = matches!(looking.roles, Some((_, Some(asked))) if asked == id);
            if roles {
                looking.roles = looking.roles.map(|(ws, _)| (ws, None));
            }
            let members = looking.members.answered(id, result, now);
            if !members && !roles {
                return;
            }
            members
        };
        if members && result.is_err() {
            self.ask_after_a_rest(cx);
        } else if members && !self.pausing() {
            // What was typed while it was on its way.
            self.ask_members(cx);
        }
        self.editor
            .update(cx, |editor, cx| editor.refresh_mentions(cx));
    }

    /// A connection opened: nothing asked on the one before will be answered, and a mention
    /// being typed is asked for again.
    pub(crate) fn look_again(&mut self, cx: &mut Context<Self>) {
        {
            let mut looking = self.looking.borrow_mut();
            looking.members.reconnected();
            looking.roles = None;
            looking.pause.cancel();
            looking.rest = None;
        }
        self.look_for_members(cx);
        self.editor
            .update(cx, |editor, cx| editor.refresh_mentions(cx));
    }
}
