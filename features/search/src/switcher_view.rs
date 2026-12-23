//! The quick switcher's field and results (docs/04 §9.9 "Quick switcher", catalog 12.1): the
//! model is [`SwitcherModel`]; this view types, asks the server, moves the keyboard's place and
//! draws.
//!
//! **What it asks.** Once the typing pauses the server is asked for the channels
//! (`search_channels`), the DMs and the open workspace's members matching the field, one request
//! of each kind at a time (their rate is five a second): a change while one is on its way waits
//! for its answer, then asks for the field as it is then. Each answer replaces that kind's last; the
//! model ranks them against the field as it is now, so a result that still matches stays while
//! the next is on its way.
//!
//! **Keys.** Focus stays in the field. ↑ ↓ move the keyboard's place among the rows (the list
//! box's current option, which screen readers follow), kept in view; Enter opens the row there, a click any
//! row ([`SwitcherEvent::Chose`]). Esc closes the switcher.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, Styled as _, Subscription, Window, div,
};
use kizuna_client_core::backend::conversation::search_query;
use kizuna_client_core::backend::{ConversationReply, DirectoryReply, MemberQuery};
use kizuna_client_engine::{ConversationIntent, DirectoryIntent};
use kizuna_client_view::search::{Destination, Found, SwitcherArgs, SwitcherModel, words};
use kizuna_session::{
    CommandId, Feed, Intent, Outcome, Reply, Session, SessionEvent, WorkspaceId, rendered,
};
use kizuna_ui_kit::form::Debounce;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::IntoView;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::{TextEditor, TextEditorEvent};

use crate::names::SWITCHER_VIEW;
use crate::switcher_rows;

/// How many of each kind the server is asked for.
const FOUND_MAX: u32 = 20;

/// What the switcher asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitcherEvent {
    /// Open where this row goes (the switcher closes at once).
    Chose(Destination),
}

/// What the server is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Channels,
    Dms,
    Members,
}

/// One kind's request: the one on its way (and the words it asked about), and whether the
/// field changed since.
#[derive(Default)]
struct Asking {
    on_its_way: Option<CommandId>,
    again: bool,
}

/// The quick switcher's field and results. Make it with `cx.new` and [`SwitcherView::new`].
pub struct SwitcherView {
    session: Entity<Session>,
    editor: Entity<TextEditor>,
    feed: Feed<SwitcherModel>,
    /// The keyboard's place: where its row goes (`None`: the first row), found again in
    /// each rebuild, so a merge that re-ranks the rows keeps it on the same place.
    place: Option<Destination>,
    into_view: IntoView,
    typing: Debounce,
    channels: Asking,
    dms: Asking,
    members: Asking,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<SwitcherEvent> for SwitcherView {}

impl SwitcherView {
    /// The switcher, `workspace` open (its channels first among equals, its members asked
    /// about).
    pub fn new(
        session: Entity<Session>,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = cx.new(|cx| {
            TextEditor::single_line(words::SWITCHER_FIELD, cx)
                .leading(Icon::Search)
                .pass_arrows()
                .frameless()
        });
        editor.update(cx, |e, cx| {
            e.set_placeholder(words::SWITCHER_PLACEHOLDER, cx)
        });
        let subscriptions = [
            cx.subscribe_in(
                &editor,
                window,
                |view: &mut Self, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Changed => view.typed(cx),
                    TextEditorEvent::Submit => view.choose(view.current(), cx),
                },
            ),
            cx.subscribe(&session, |view: &mut Self, _, event: &SessionEvent, cx| {
                view.replied(event, cx);
            }),
        ];
        let args = SwitcherArgs {
            workspace,
            ..SwitcherArgs::default()
        };
        let feed = Feed::new(&session, args, |v: &mut Self| &mut v.feed, cx);
        Self {
            session,
            editor,
            feed,
            place: None,
            into_view: IntoView::default(),
            typing: Debounce::default(),
            channels: Asking::default(),
            dms: Asking::default(),
            members: Asking::default(),
            _subscriptions: subscriptions,
        }
    }

    /// The field: what the panel draws at its top.
    #[must_use]
    pub const fn editor(&self) -> &Entity<TextEditor> {
        &self.editor
    }

    /// The field as the panel draws it: ↑ ↓ in it (which the editor passes on) move the
    /// keyboard's place in `view`'s rows.
    pub fn field(view: &Entity<Self>, cx: &App) -> AnyElement {
        let editor = view.read(cx).editor.clone();
        let (down, up) = (view.downgrade(), view.downgrade());
        div()
            .on_action(move |_: &MoveDown, _, cx| {
                let _ = down.update(cx, |v, cx| v.move_by(1, cx));
            })
            .on_action(move |_: &MoveUp, _, cx| {
                let _ = up.update(cx, |v, cx| v.move_by(-1, cx));
            })
            .child(editor)
            .into_any_element()
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle().clone()
    }

    /// The rows scroll through `scroll` (the panel's results): the keyboard's place is kept in
    /// sight in it.
    pub fn scrolls_in(&mut self, scroll: &ScrollHandle) {
        self.into_view = IntoView::of(scroll);
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &SwitcherModel {
        self.feed.model()
    }

    /// The keyboard's place: its row's index (the first if its place is gone).
    #[must_use]
    pub fn current(&self) -> usize {
        self.place
            .and_then(|place| self.feed.model().rows().position(|r| same(r.open, place)))
            .unwrap_or(0)
    }

    fn args(&self) -> SwitcherArgs {
        self.feed.memo().args().clone()
    }

    fn set_args(&mut self, args: SwitcherArgs, cx: &mut Context<Self>) {
        self.feed.set_args(args, |v: &mut Self| &mut v.feed, cx);
        cx.notify();
    }

    /// The field changed: the rows follow it, and once the typing pauses the server is asked.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let mut args = self.args();
        args.query = self.editor.read(cx).editor().plain_text();
        self.place = None;
        let query = search_query(&args.query).unwrap_or_default();
        if query.is_empty() {
            args.found = Found::default();
        }
        self.set_args(args, cx);
        // The first row now is the keyboard's place: what the server finds later merges in
        // around it, and doesn't move it.
        self.place = self.feed.model().row(0).map(|r| r.open);
        self.into_view.moved_to(0);
        if query.is_empty() {
            self.typing.cancel();
            return;
        }
        // Not empty-handed yet: the server hasn't been asked.
        self.set_waiting(true, cx);
        self.typing.restart(cx, |view, cx| {
            for kind in [Kind::Channels, Kind::Dms, Kind::Members] {
                view.ask(kind, cx);
            }
            view.wait(cx);
        });
    }

    fn asking(&mut self, kind: Kind) -> &mut Asking {
        match kind {
            Kind::Channels => &mut self.channels,
            Kind::Dms => &mut self.dms,
            Kind::Members => &mut self.members,
        }
    }

    /// Asks the server about the field for `kind`, unless one is on its way (then once it is
    /// answered).
    fn ask(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.asking(kind).on_its_way.is_some() {
            self.asking(kind).again = true;
            return;
        }
        let args = self.args();
        let typed = args.query.trim().to_owned();
        if search_query(&typed).unwrap_or_default().is_empty() {
            return;
        }
        let intent = match kind {
            Kind::Channels => Intent::Conversation(ConversationIntent::SearchChannels {
                query: typed,
                workspace: None,
                limit: FOUND_MAX,
            }),
            Kind::Dms => Intent::Conversation(ConversationIntent::SearchDms {
                query: typed,
                limit: FOUND_MAX,
            }),
            Kind::Members => {
                let Some(workspace) = args.workspace else {
                    return;
                };
                let mut query = MemberQuery::everyone(workspace);
                query.query = typed;
                query.limit = FOUND_MAX;
                Intent::Directory(DirectoryIntent::FetchMembers { query })
            }
        };
        let answer = self.session.update(cx, |s, cx| s.handle(intent, cx));
        if let Outcome::Sent(id) = answer {
            let asking = self.asking(kind);
            asking.on_its_way = Some(id);
            asking.again = false;
        }
    }

    /// Whether any answer is on its way (the empty line waits for them).
    fn wait(&mut self, cx: &mut Context<Self>) {
        let waiting = self.typing.waiting()
            || [&self.channels, &self.dms, &self.members]
                .iter()
                .any(|a| a.on_its_way.is_some());
        self.set_waiting(waiting, cx);
    }

    fn set_waiting(&mut self, waiting: bool, cx: &mut Context<Self>) {
        let mut args = self.args();
        if args.waiting != waiting {
            args.waiting = waiting;
            self.set_args(args, cx);
        }
    }

    /// The server answered one of the searches on its way.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        let kind = [Kind::Channels, Kind::Dms, Kind::Members]
            .into_iter()
            .find(|k| self.asking(*k).on_its_way == Some(*id));
        let Some(kind) = kind else {
            return;
        };
        let again = {
            let asking = self.asking(kind);
            asking.on_its_way = None;
            std::mem::take(&mut asking.again)
        };
        let mut args = self.args();
        match (kind, result) {
            (Kind::Channels, Ok(Reply::Conversation(ConversationReply::ChannelMatches(c)))) => {
                args.found.channels.clone_from(c);
            }
            (Kind::Dms, Ok(Reply::Conversation(ConversationReply::Dms(page)))) => {
                args.found.dms.clone_from(&page.dms);
            }
            (Kind::Members, Ok(Reply::Directory(DirectoryReply::Members(page)))) => {
                args.found.people.clone_from(&page.members);
            }
            // A failed search leaves what is loaded to show.
            _ => {}
        }
        self.set_args(args, cx);
        if again {
            self.ask(kind, cx);
        }
        self.wait(cx);
    }

    /// ↑ ↓ in the field.
    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.feed.model().len();
        if len == 0 {
            return;
        }
        let current = self.current();
        let next = current.saturating_add_signed(delta).min(len - 1);
        if next != current || self.place.is_none() {
            self.place = self.feed.model().row(next).map(|r| r.open);
            self.into_view.moved_to(next);
            cx.notify();
        }
    }

    /// Opens row `index` (Enter on the keyboard's place, or a click).
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.feed.model().row(index) {
            cx.emit(SwitcherEvent::Chose(row.open));
        }
    }
}

impl Render for SwitcherView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SWITCHER_VIEW, cx);
        let model = self.feed.model().clone();
        let this = cx.weak_entity();
        let theme = std::sync::Arc::clone(cx.theme());
        let choose = move |index, cx: &mut App| {
            let _ = this.update(cx, |view, cx| view.choose(index, cx));
        };
        let rows = switcher_rows::rows(&model, self.current(), &self.into_view, &theme, choose);
        div().id("switcher").flex().flex_col().child(rows)
    }
}

/// Whether `a` and `b` go to the same place (a channel found by the server not joined, then
/// joined, is the same channel).
fn same(a: Destination, b: Destination) -> bool {
    match (a, b) {
        (Destination::Channel { channel: x, .. }, Destination::Channel { channel: y, .. })
        | (Destination::Dm { channel: x }, Destination::Dm { channel: y }) => x == y,
        (Destination::Person { person: x }, Destination::Person { person: y }) => x == y,
        _ => false,
    }
}
