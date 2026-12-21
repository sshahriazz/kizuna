//! The Inbox (docs/04 §9.11; the sample's `inbox.rs`): the toolbar (the filter chips with their
//! unread counts, the unread line, "Mark all read" and the notification settings), then the
//! chosen filter's rows, newest first, in a scroll area; older ones load as the list nears its
//! end.
//!
//! **Keys.** Tab reaches the chips (one stop: ← → Home End between them; Space or Enter
//! toggles one), the toolbar's buttons, then the list (one stop: ↑ ↓ Home End). Enter opens a
//! row where it happened and marks it read; M marks it read or unread.

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, Task, Window, div,
};
use kizuna_client_core::backend::{NotificationId, NotificationKind, NotificationTarget};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::inbox::invites::{self as invite_words, InvitesArgs, InvitesModel};
use kizuna_client_view::inbox::{
    InboxArgs, InboxModel, InboxState, KINDS, Target, kind_label, words,
};
use kizuna_session::{Feed, Intent, Session, WorkspaceId, rendered};
use kizuna_ui_kit::button::{ButtonStyle, Popup, button, icon_button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed, keyed_keys};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::callout;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};

use crate::clock::Clock;
use crate::names::SCREEN_VIEW;
use crate::{INBOX_LIST, ToggleRead, invites, rows, settings};

/// How many rows the skeleton stands for.
const SKELETON_ROWS: usize = 6;

/// What the screen asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxEvent {
    /// Show where a notification happened.
    Open(Target),
    /// An invite was accepted: open the workspace joined (G27).
    Joined(WorkspaceId),
}

/// The Inbox. Make it with `cx.new` and [`InboxScreen::new`]; keep it while the shell lives.
pub struct InboxScreen {
    pub(crate) session: Entity<Session>,
    pub(crate) feed: Feed<InboxModel>,
    root: FocusHandle,
    mark_all: FocusHandle,
    settings: FocusHandle,
    /// The invites row's View invites (G27).
    view_invites: FocusHandle,
    /// The invites waiting, for the row over the list.
    invites: Feed<InvitesModel>,
    retry: FocusHandle,
    /// The rows' roving focus, labelled by their notifications' ids (so focus stays on a row
    /// as others come and go).
    pub(crate) list: Entity<RovingList>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) dialog: Slot<Dialog>,
    /// The invites' dialog (its own, so only View invites reads as expanded).
    pub(crate) invites_dialog: Slot<Dialog>,
    /// How many rows there were when the list nearing its end asked for the next page: asked
    /// once per page.
    pub(crate) asked_at: Option<usize>,
    /// The row the keyboard last moved to, scrolled into view.
    pub(crate) shown_focus: Option<usize>,
    /// The model build the rows were last labelled from.
    labelled: Option<u64>,
    _minutes: Task<()>,
}

impl EventEmitter<InboxEvent> for InboxScreen {}

fn feed(screen: &mut InboxScreen) -> &mut Feed<InboxModel> {
    &mut screen.feed
}

fn invites_feed(screen: &mut InboxScreen) -> &mut Feed<InvitesModel> {
    &mut screen.invites
}

impl InboxScreen {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let clock = Clock::current(cx);
        let args = InboxArgs {
            window: ListWindow::top(ListWindow::MAX_ROWS),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let feed = Feed::new(&session, args, feed, cx);
        let now_ms = clock.now_ms();
        invites::want(&session, cx);
        let invites = Feed::new(&session, InvitesArgs { now_ms }, invites_feed, cx);
        let list = cx.new(|cx| RovingList::new(Vec::new(), false, cx));
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut screen = Self {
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
            scroll: ScrollHandle::new(),
            asked_at: None,
            shown_focus: None,
            labelled: None,
            _minutes: Self::minutes(cx),
        };
        let wanted = screen.session.read(cx).engine().notifications().wanted();
        if !wanted {
            screen.choose(None, cx);
        }
        screen.labels(cx);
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
        self.asked_at = None;
        self.intent(
            Intent::ReadState(ReadStateIntent::FetchNotifications { kind }),
            cx,
        );
    }

    /// Opens row `index` where it happened, marking it read.
    pub(crate) fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.feed.model().rows.get(index).cloned() else {
            return;
        };
        self.list.update(cx, |list, _| list.select(index));
        if row.unread {
            self.mark(row.id, true, cx);
        }
        cx.emit(InboxEvent::Open(row.target));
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
        let Some(index) = self.list.read(cx).focused(window) else {
            return;
        };
        // An unread row is marked read; a read one, unread again.
        if let Some(row) = self.feed.model().rows.get(index) {
            self.mark(row.id, row.unread, cx);
        }
    }

    /// Every notification read.
    fn mark_all_read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = NotificationTarget::All;
        self.intent(
            Intent::ReadState(ReadStateIntent::SetNotificationsRead { target, read: true }),
            cx,
        );
        // The button is disabled now: focus moves to the list.
        let active = {
            let list = self.list.read(cx);
            (!list.is_empty()).then(|| list.handle(list.active()))
        };
        if let Some(handle) = active {
            window.focus(&handle, cx);
        }
    }

    /// The list's roving focus follows the rows in the model (once per build).
    pub(crate) fn labels(&mut self, cx: &mut Context<Self>) {
        let build = self.feed.memo().builds();
        if self.labelled == Some(build) {
            return;
        }
        self.labelled = Some(build);
        let labels: Vec<SharedString> = self
            .feed
            .model()
            .rows
            .as_slice()
            .iter()
            .map(|r| r.id.to_string().into())
            .collect();
        self.list.update(cx, |list, cx| list.set_labels(labels, cx));
    }

    /// The toolbar: the chips, the unread line, Mark all read and the settings.
    fn toolbar(
        &self,
        model: &InboxModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chips_id = ElementId::Name("inbox-filters".into());
        let names: Vec<SharedString> = KINDS.iter().map(|k| kind_label(*k).into()).collect();
        let roving = keyed(&chips_id, names, false, window, cx);
        let screen = cx.weak_entity();
        let chips = model.filters.iter().enumerate().map(|(i, f)| {
            let kind = f.kind;
            let screen = screen.clone();
            let chip = filter_chip(("inbox-filter", i), f.label.clone())
                .toggle_state(f.chosen)
                .focusable(&roving.read(cx).handle(i))
                .on_toggle(move |_, _, cx| {
                    let _ = screen.update(cx, |s, cx| s.choose(kind, cx));
                });
            match rows::glyph(kind) {
                Some(icon) => chip.icon(icon).into_any_element(),
                None => chip.into_any_element(),
            }
        });
        let theme = cx.theme();
        let chips = keyed_keys(
            div()
                .id(chips_id)
                .role(Role::Group)
                .aria_label(SharedString::from(words::SHOW))
                .flex()
                .items_center()
                .gap(theme.space.s2)
                .children(chips),
            Axis::Horizontal,
            &roving,
        );
        let unread = div()
            .flex_1()
            .min_w_0()
            .child(kizuna_ui_kit::text::caption(model.unread_label.clone()).truncate());
        let mark_all = button("inbox-mark-all", words::MARK_ALL_READ)
            .variant(ButtonStyle::Ghost)
            .icon(Icon::Check)
            // It marks every notification read, whichever filter shows: so it waits on all.
            .disabled(model.filters.iter().all(|f| f.unread == 0))
            .focusable(&self.mark_all)
            .on_click(cx.listener(|s, _, window, cx| s.mark_all_read(window, cx)));
        let open_settings = icon_button(
            "inbox-settings",
            Icon::Settings,
            words::NOTIFICATION_SETTINGS,
        )
        .popup(Popup::Dialog)
        .expanded(self.dialog.is_open())
        .focusable(&self.settings)
        .on_click(cx.listener(|s, _, window, cx| {
            settings::open(s, |s: &mut Self| &mut s.dialog, window, cx);
        }));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.space.s3)
            .px(theme.space.s4)
            .py(theme.space.s2)
            .child(chips)
            .child(unread)
            .child(mark_all)
            .child(open_settings)
            .into_any_element()
    }

    /// The rows in their scroll area: the list's one Tab stop, ↑ ↓ Home End between rows.
    fn rows(&self, model: &InboxModel, cx: &mut Context<Self>) -> AnyElement {
        let screen = cx.weak_entity();
        let list = self.list.read(cx);
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .filter(|(i, _)| *i < list.len())
            .map(|(i, row)| rows::row(row, i, &list.handle(i), screen.clone()).into_any_element())
            .collect();
        let theme = cx.theme();
        let area = scroll_area("inbox-scroll")
            .track(&self.scroll)
            .children(items);
        let body = keyed_keys(
            div()
                .id("inbox-list")
                .role(Role::List)
                .aria_label(SharedString::from(model.a11y_label.clone()))
                .size_full()
                .px(theme.space.s2),
            Axis::Vertical,
            &self.list,
        );
        div()
            .key_context(INBOX_LIST)
            .size_full()
            .child(body.child(area))
            .into_any_element()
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
        self.labels(cx);
        self.list.update(cx, |list, _| list.sync(window));
        self.follow_focus(window, cx);
        self.near_end(cx);
        let model = self.feed.model();
        let toolbar = self.toolbar(model, window, cx);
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
            InboxState::Ready => self.rows(model, cx),
        };
        // The next page failed: said under the list, with Try again.
        let more_failed = (model.state == InboxState::Ready && model.error.is_some()).then(|| {
            let screen = cx.weak_entity();
            inline_error("inbox-more-failed", words::LOAD_MORE_FAILED).on_retry(move |_, _, cx| {
                let _ = screen.update(cx, |s, cx| s.more(cx));
            })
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
            .children(overlay)
            .children(invites)
    }
}
