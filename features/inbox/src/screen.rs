//! The Inbox (docs/04 §9.11; the sample's `inbox.rs`): the toolbar (the filter chips with their
//! unread counts, the unread line, "Preview a notification", "Mark all read" and the
//! notification settings), then the chosen filter's rows, newest first ([`crate::list`]); older
//! ones load as the list nears its end.
//!
//! **Keys.** ⌘⇧I opens it with focus in the list. Tab reaches the chips (one stop: ← → Home End
//! between them; Space or Enter toggles one), the toolbar's buttons, then the list (one stop:
//! ↑ ↓ Home End, a name's first letters). Enter opens a row where it happened and marks it
//! read; M marks it read or unread.

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Task, Window, div,
};
use kizuna_client_core::backend::{NotificationId, NotificationKind, NotificationTarget};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::inbox::invites::{self as invite_words, InvitesArgs, InvitesModel};
use kizuna_client_view::inbox::{
    Destination, InboxArgs, InboxModel, InboxState, KINDS, kind_label, words,
};
use kizuna_session::{Feed, Intent, Session, WorkspaceId, rendered};
use kizuna_ui_kit::button::{Popup, button};
use kizuna_ui_kit::focus::RovingList;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::{
    SkeletonShape, callout, empty_state, inline_error, screen_error, skeleton,
};
use kizuna_ui_kit::text::caption;

use crate::clock::Clock;
use crate::list::InboxList;
use crate::names::SCREEN_VIEW;
use crate::{ToggleRead, invites, rows};

/// How many rows the skeleton stands for.
const SKELETON_ROWS: usize = 6;

/// What the screen asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxEvent {
    /// Show where a notification happened.
    Open(Destination),
    /// Show a sample notification ([`crate::Alerts::preview`]).
    Preview,
    /// An invite was accepted: open the workspace joined (G27).
    Joined(WorkspaceId),
}

/// The Inbox. Make it with `cx.new` and [`InboxScreen::new`]; keep it while the shell lives.
pub struct InboxScreen {
    pub(crate) session: Entity<Session>,
    pub(crate) feed: Feed<InboxModel>,
    root: FocusHandle,
    /// The filter chips' roving focus.
    pub(crate) chips: Entity<RovingList>,
    pub(crate) preview: FocusHandle,
    pub(crate) mark_all: FocusHandle,
    pub(crate) settings: FocusHandle,
    /// The invites row's View invites (G27).
    view_invites: FocusHandle,
    /// The invites waiting, for the row over the list.
    invites: Feed<InvitesModel>,
    retry: FocusHandle,
    pub(crate) list: InboxList,
    /// Focus goes to the list as soon as there is one (⌘⇧I), unless it has moved on.
    landing: bool,
    pub(crate) dialog: Slot<Dialog>,
    /// The invites' dialog (its own, so only View invites reads as expanded).
    pub(crate) invites_dialog: Slot<Dialog>,
    _minutes: Task<()>,
}

impl EventEmitter<InboxEvent> for InboxScreen {}

pub(crate) fn feed(screen: &mut InboxScreen) -> &mut Feed<InboxModel> {
    &mut screen.feed
}

fn invites_feed(screen: &mut InboxScreen) -> &mut Feed<InvitesModel> {
    &mut screen.invites
}

impl InboxScreen {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let clock = Clock::current(cx);
        let args = InboxArgs {
            window: ListWindow::around(&(0..0), usize::MAX),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let now_ms = clock.now_ms();
        invites::want(&session, cx);
        let invites = Feed::new(&session, InvitesArgs { now_ms }, invites_feed, cx);
        let names = KINDS.iter().map(|k| kind_label(*k).into()).collect();
        let chips = cx.new(|cx| RovingList::new(names, false, cx));
        let list = InboxList::new(cx);
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut screen = Self {
            chips,
            preview: stop(cx),
            mark_all: stop(cx),
            settings: stop(cx),
            view_invites: stop(cx),
            invites,
            retry: stop(cx),
            dialog: Slot::new(&root),
            invites_dialog: Slot::new(&root),
            root,
            session,
            feed,
            list,
            landing: false,
            _minutes: Self::minutes(cx),
        };
        let wanted = screen.session.read(cx).engine().notifications().wanted();
        if !wanted {
            screen.choose(None, cx);
        }
        screen.relist(cx);
        screen
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &InboxModel {
        self.feed.model()
    }

    /// Hands the engine `intent`.
    pub(crate) fn intent(&self, intent: Intent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// Shows `kind`'s notifications (`None`: every kind's), from their first page.
    pub(crate) fn choose(&mut self, kind: Option<NotificationKind>, cx: &mut Context<Self>) {
        self.list.start_again();
        self.intent(
            Intent::ReadState(ReadStateIntent::FetchNotifications { kind }),
            cx,
        );
    }

    /// Opens notification `id` where it happened, marking it read.
    pub(crate) fn open(&mut self, id: NotificationId, cx: &mut Context<Self>) {
        let Some((index, unread, to)) = self.held(id, cx) else {
            return;
        };
        self.list.rows.select(index);
        if unread {
            self.mark(id, true, cx);
        }
        cx.emit(InboxEvent::Open(to));
    }

    /// Notification `id` as held: its place, whether it is unread, and what it is about.
    fn held(&self, id: NotificationId, cx: &App) -> Option<(usize, bool, Destination)> {
        let rows = self.session.read(cx).engine().notifications().rows();
        let index = rows.iter().position(|n| n.id == id)?;
        let n = &rows[index];
        let to = Destination {
            workspace: n.workspace,
            conversation: n.channel,
            message: Some(n.message),
        };
        Some((index, !n.read, to))
    }

    /// Marks notification `id` read or unread.
    fn mark(&self, id: NotificationId, read: bool, cx: &mut Context<Self>) {
        let target = NotificationTarget::Ids(vec![id]);
        self.intent(
            Intent::ReadState(ReadStateIntent::SetNotificationsRead { target, read }),
            cx,
        );
    }

    /// M: the focused row read, or unread again.
    fn toggle_read(&mut self, _: &ToggleRead, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.list.focused(window) else {
            return;
        };
        // An unread row is marked read; a read one, unread again.
        if let Some((_, unread, _)) = self.held(id, cx) {
            self.mark(id, unread, cx);
        }
    }

    /// Every notification read.
    pub(crate) fn mark_all_read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = NotificationTarget::All;
        self.intent(
            Intent::ReadState(ReadStateIntent::SetNotificationsRead { target, read: true }),
            cx,
        );
        // The button is disabled now: focus moves to the list.
        self.focus_content(window, cx);
    }

    /// Focus to the list as soon as its first page is in (⌘⇧I).
    pub fn land(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.root, cx);
        self.landing = true;
        cx.notify();
    }

    /// Focus to the list, or to the filter chips with nothing listed.
    fn focus_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.rows.is_empty() {
            let chips = self.chips.clone();
            chips.update(cx, |chips, cx| chips.focus_active(window, cx));
        } else {
            self.list.rows.focus_active(window, cx);
        }
    }
}

impl InboxScreen {
    /// The invites waiting (G27): one line over the notifications, with View invites, which
    /// opens the list in a dialog; accepting one there opens its workspace.
    fn invites_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = self.invites.model().summary.clone()?;
        let open = button("inbox-view-invites", invite_words::VIEW)
            .popup(Popup::Dialog)
            .expanded(self.invites_dialog.is_open())
            .focusable(&self.view_invites)
            .on_click(cx.listener(|s, _, window, cx| {
                invites::open(
                    s,
                    |s: &mut Self| &mut s.invites_dialog,
                    |_, workspace, cx| cx.emit(InboxEvent::Joined(workspace)),
                    window,
                    cx,
                );
            }));
        let theme = cx.theme();
        Some(
            div()
                .flex_none()
                .px(theme.space.s4)
                .pb(theme.space.s2)
                .child(
                    callout("inbox-invites", Tone::Accent, summary)
                        .icon(Icon::UserPlus)
                        .action(open),
                )
                .into_any_element(),
        )
    }
}

impl Render for InboxScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SCREEN_VIEW, cx);
        self.relist(cx);
        if self.landing && self.feed.model().state != InboxState::Loading {
            self.landing = false;
            if self.root.is_focused(window) {
                self.focus_content(window, cx);
            }
        }
        let model = self.feed.model().clone();
        let toolbar = self.toolbar(&model, window, cx);
        let retry = cx.listener(|s: &mut Self, _: &gpui::ClickEvent, _, cx| {
            s.choose(s.feed.model().chosen, cx);
        });
        let body = match model.state {
            InboxState::Loading => skeleton(
                "inbox-loading",
                words::LOADING,
                SkeletonShape::Rows(SKELETON_ROWS),
            )
            .into_any_element(),
            InboxState::Failed => screen_error(
                "inbox-failed",
                words::LOAD_FAILED,
                words::LOAD_FAILED_SENTENCE,
            )
            .focusable(&self.retry)
            .on_retry(retry)
            .into_any_element(),
            InboxState::Ready if model.rows.total == 0 => {
                let (headline, sentence) = model.empty;
                let icon = rows::glyph(model.chosen).unwrap_or(Icon::Inbox);
                empty_state("inbox-empty", icon, headline)
                    .sentence(sentence)
                    .into_any_element()
            }
            InboxState::Ready => self.rows(&model, window, cx),
        };
        // The next page failed: said under the list, with Try again.
        let more_failed = (model.state == InboxState::Ready && model.error.is_some()).then(|| {
            let screen = cx.weak_entity();
            inline_error("inbox-more-failed", words::LOAD_MORE_FAILED).on_retry(move |_, _, cx| {
                let _ = screen.update(cx, |s, cx| s.more(cx));
            })
        });
        // As many as are kept: said under the last, since no more will come.
        let full = (model.state == InboxState::Ready && model.full).then(|| {
            let theme = cx.theme();
            let line = div()
                .id("inbox-full")
                .role(Role::Status)
                .aria_label(words::full())
                .flex_none()
                .px(theme.space.s4)
                .py(theme.space.s2)
                .child(caption(words::full()));
            live(line, Politeness::Polite)
        });
        let overlay = self.dialog.render();
        let invites = self.invites_dialog.render();
        div()
            .id("inbox-screen")
            .track_focus(&self.root)
            .on_action(cx.listener(Self::toggle_read))
            .size_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .children(self.invites_row(cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
            .children(more_failed)
            .children(full)
            .children(overlay)
            .children(invites)
    }
}
