//! The channel browser (slice 5.2; the main pane's "Browse channels", the workspace menu's):
//! a search field over every channel you may see in the workspace, as a list box (one Tab
//! stop, ↑ ↓; ↓ from the field). Each row says what the channel is, how many are in it and
//! its topic; its action (on hover, in its menu on right-click or Shift+F10, and Enter on a row
//! you aren't in) joins it, shows a hidden one, leaves or hides it, disabled with the reason
//! where it can't (the default channel). Enter on a channel in your sidebar opens it.
//!
//! The search is the server's (`conversation.browse_channels`, reply-only): asked once the
//! typing pauses (empty: every channel), or at once with Enter or Try again, its answer kept
//! here. Only the latest search's answer shows; what shows stays while it is on its way. A
//! query longer than the contract takes isn't sent: the field says so.

use gpui::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, MouseButton,
    MouseDownEvent, Subscription,
};
use kizuna_client_core::backend::conversation::browse_query;
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Glyph;
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channels::words::{BROWSE_LIST, BROWSE_LOADING, BROWSE_SEARCH};
use kizuna_client_view::channels::{BrowseArgs, BrowseModel, BrowseState};
use kizuna_session::{
    ChannelId, CommandId, ConversationReply, Feed, Intent, Outcome, Reply, Session, SessionEvent,
    WorkspaceId, rendered,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::form::{Debounce, FieldLayout, FormField, TextField};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ChannelKind, RowKind, RowRole, list_item};
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::{IntoView, scroll_area};
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::{OpenContextMenu, TextEditorEvent};

use crate::names::BROWSE_VIEW;
use crate::{ChannelDialogs, ChannelsEvent};

mod acts;

use acts::icon_of;

/// The channel browser of one workspace.
pub struct BrowseScreen {
    session: Entity<Session>,
    dialogs: Entity<ChannelDialogs>,
    workspace: WorkspaceId,
    args: BrowseArgs,
    feed: Feed<BrowseModel>,
    field: Entity<TextField>,
    rows: RovingList,
    /// Keeps the row the keyboard is on in sight.
    into_view: IntoView,
    labelled: Option<u64>,
    /// The pause in the typing a search waits for.
    typing: Debounce,
    /// The search on its way, and its words.
    asked: Option<(CommandId, String)>,
    /// Joins, leaves, hides on their way.
    pending: Vec<(CommandId, ChannelId)>,
    /// A row's menu while open, the focused row's bounds (Shift+F10 opens it under the row),
    /// and the screen's own focus (where the menu gives it back if its row is gone).
    menu: Slot<Menu>,
    row_bounds: TriggerBounds,
    root: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ChannelsEvent> for BrowseScreen {}

fn feed(screen: &mut BrowseScreen) -> &mut Feed<BrowseModel> {
    &mut screen.feed
}

fn rows_of(screen: &mut BrowseScreen) -> &mut RovingList {
    &mut screen.rows
}

/// The kit's glyph for a channel's.
const fn kind_of(glyph: Glyph) -> ChannelKind {
    match glyph {
        Glyph::ForumChannel => ChannelKind::Forum,
        _ => ChannelKind::Text,
    }
}

impl BrowseScreen {
    pub fn new(
        session: Entity<Session>,
        dialogs: Entity<ChannelDialogs>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = BrowseArgs {
            workspace: Some(workspace),
            window: RowWindow::top(RowWindow::MAX_ROWS),
            ..BrowseArgs::default()
        };
        let model = Feed::new(&session, args.clone(), feed, cx);
        let field = cx.new(|cx| TextField::filter(BROWSE_SEARCH, cx));
        let editor = field.read(cx).editor().clone();
        let subscriptions = vec![
            cx.subscribe(
                &editor,
                |s: &mut Self, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => s.typed(cx),
                    TextEditorEvent::Submit => s.search(cx),
                },
            ),
            cx.subscribe(&session, |s: &mut Self, _, event: &SessionEvent, cx| {
                s.replied(event, cx);
            }),
        ];
        let root = cx.focus_handle();
        let mut screen = Self {
            session,
            dialogs,
            workspace,
            args,
            feed: model,
            field,
            rows: RovingList::new(Vec::new(), false, cx),
            into_view: IntoView::default(),
            labelled: None,
            typing: Debounce::default(),
            asked: None,
            pending: Vec::new(),
            menu: Slot::new(&root),
            row_bounds: TriggerBounds::new(),
            root,
            _subscriptions: subscriptions,
        };
        screen.search(cx);
        screen
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &BrowseModel {
        self.feed.model()
    }

    /// The search field (tests).
    #[must_use]
    pub const fn field(&self) -> &Entity<TextField> {
        &self.field
    }

    fn set_args(&mut self, cx: &mut Context<Self>) {
        self.feed.set_args(self.args.clone(), feed, cx);
    }

    fn intent(&self, intent: ConversationIntent, cx: &mut Context<Self>) -> Outcome {
        self.session
            .update(cx, |s, cx| s.handle(Intent::Conversation(intent), cx))
    }

    /// The field's words, or why they can't be searched (too long: said under the field).
    fn query(&self, cx: &mut Context<Self>) -> Option<String> {
        let editor = self.field.read(cx).editor().clone();
        let text = editor.read(cx).editor().plain_text();
        let query = browse_query(&text).map(str::to_owned);
        let rule = query.as_ref().err().map(|r| SharedString::new_static(r));
        editor.update(cx, |e, cx| e.set_error(rule, cx));
        query.ok()
    }

    /// The field changed: once the typing pauses its words are searched, unless their answer is
    /// here (it shows, a failure since gone) or on its way.
    fn typed(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        let Some(query) = self.query(cx) else {
            return;
        };
        let same = match &self.asked {
            Some((_, asked)) => *asked == query,
            None => self.args.found.is_some() && self.args.query == query,
        };
        if !same {
            self.typing.restart(cx, Self::search);
        } else if self.asked.is_none() && self.args.failed.take().is_some() {
            // Another search failed since: what this one found shows again.
            self.set_args(cx);
        }
    }

    /// Asks for the channels matching the field (all, while it is empty) now.
    fn search(&mut self, cx: &mut Context<Self>) {
        self.typing.cancel();
        let Some(query) = self.query(cx) else {
            return;
        };
        if self
            .asked
            .as_ref()
            .is_some_and(|(_, asked)| *asked == query)
        {
            return;
        }
        let search = ConversationIntent::BrowseChannels {
            workspace: self.workspace,
            query: query.clone(),
        };
        self.args.failed = None;
        match self.intent(search, cx) {
            Outcome::Sent(id) => {
                self.asked = Some((id, query));
                // After delay-pending the field sways and "Loading channels…" is said.
                let session = self.session.downgrade();
                let waited = move |cx: &mut App| {
                    let _ = session.update(cx, |s, cx| s.announce(BROWSE_LOADING, false, cx));
                };
                self.field.update(cx, |f, cx| f.search_sent(waited, cx));
            }
            Outcome::Refused(refusal) => self.args.failed = Some(refusal.message().to_owned()),
            _ => {}
        }
        self.set_args(cx);
    }

    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if let Some(at) = self.pending.iter().position(|(p, _)| p == id) {
            let (_, channel) = self.pending.swap_remove(at);
            self.args.busy.retain(|c| *c != channel);
            if let Err(error) = result {
                let why = error.message().to_owned();
                self.session.update(cx, |s, cx| s.announce(why, true, cx));
            }
            self.set_args(cx);
            return;
        }
        let Some((_, query)) = self.asked.take_if(|(asked, _)| asked == id) else {
            return;
        };
        self.field.update(cx, |f, cx| f.search_answered(cx));
        let mut searched = false;
        match result {
            Ok(Reply::Conversation(ConversationReply::Browsed { channels, .. })) => {
                self.args.found = Some(channels.clone());
                searched = !query.is_empty() || !self.args.query.is_empty();
                self.args.query = query;
            }
            Ok(_) => {}
            Err(error) => self.args.failed = Some(error.message().to_owned()),
        }
        self.set_args(cx);
        // Said once something was typed: the list is new under the person's hands.
        if searched {
            let found = self.model().a11y_summary.clone();
            self.session
                .update(cx, |s, cx| s.announce(found, false, cx));
        }
    }

    fn relabel(&mut self, cx: &mut Context<Self>) {
        let builds = self.feed.memo().builds();
        if self.labelled == Some(builds) {
            return;
        }
        self.labelled = Some(builds);
        let labels = self
            .feed
            .model()
            .rows
            .iter()
            .map(|(_, row)| SharedString::from(row.name.clone()))
            .collect();
        self.rows.set_labels(labels, cx);
    }

    fn list(
        &self,
        model: &BrowseModel,
        focused: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = cx.theme().space;
        let mut list = div()
            .id("browse-list")
            .role(Role::ListBox)
            .aria_label(SharedString::new_static(BROWSE_LIST))
            .aria_description(SharedString::from(model.a11y_summary.clone()))
            .flex()
            .flex_col()
            .px(s.s2)
            .py(s.s2);
        for (i, row) in model.rows.iter().take(self.rows.len()) {
            let detail = if row.topic.is_empty() {
                row.members.clone()
            } else {
                format!("{} · {}", row.members, row.topic)
            };
            let mut item = list_item(("browse-row", i), row.name.clone())
                .kind(RowKind::Line)
                .role(RowRole::Option)
                .channel(kind_of(row.glyph), row.private)
                .detail(detail)
                .accessible_name(row.a11y_label.clone())
                .focusable(&self.rows.handle(i));
            if let Some(status) = row.status {
                item = item.time(status);
            }
            if let Some(action) = row.action {
                let icon = icon_of(action);
                let label = format!("{} #{}", action.label(), row.name);
                let acting = row.clone();
                let button = icon_button(("browse-action", i), icon, label)
                    .disabled(!row.action_choice.enabled || row.busy)
                    .on_click(cx.listener(move |s, _: &ClickEvent, window, cx| {
                        s.act(&acting, window, cx);
                    }));
                item = item.action(match row.action_choice.reason {
                    Some(why) => button.reason(why),
                    None => button,
                });
            }
            let pressed = row.clone();
            let item = item.on_click(cx.listener(move |s, _, window, cx| {
                s.pressed(&pressed, window, cx);
            }));
            list = list.child(
                div()
                    .id(("browse-row-menu", i))
                    .relative()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                            s.open_menu(i, Some(e.position), window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_action(cx.listener(move |s, _: &OpenContextMenu, window, cx| {
                        s.open_menu(i, None, window, cx);
                    }))
                    .child(self.into_view.row(focused == Some(i), item))
                    .children((focused == Some(i)).then(|| self.row_bounds.track())),
            );
        }
        let moved = |s: &mut Self, index: usize, _: &mut Window, _: &mut Context<Self>| {
            s.into_view.moved_to(index);
        };
        let list = focus::roving(list, Axis::Vertical, rows_of, moved, cx);
        let rest = model.rest.clone().map(|rest| {
            div()
                .px(s.s4)
                .pb(s.s3)
                .child(muted(rest).readable("browse-rest"))
        });
        scroll_area("browse-scroll")
            .track(self.into_view.handle())
            .child(list)
            .children(rest)
            .into_any_element()
    }

    fn body(
        &self,
        model: &BrowseModel,
        focused: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match (&model.state, model.note) {
            (BrowseState::Loading, note) => skeleton(
                "browse-loading",
                note.unwrap_or_default(),
                SkeletonShape::Rows(6),
            )
            .into_any_element(),
            (BrowseState::Failed(why), note) => {
                screen_error("browse-failed", note.unwrap_or_default(), why.clone())
                    .on_retry(cx.listener(|s, _: &ClickEvent, _, cx| s.search(cx)))
                    .into_any_element()
            }
            (BrowseState::Ready, Some(note)) => empty_state("browse-empty", Icon::Search, note)
                .level(2)
                .into_any_element(),
            (BrowseState::Ready, None) => self.list(model, focused, cx),
        }
    }
}

impl Render for BrowseScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(BROWSE_VIEW, cx);
        self.rows.sync(window);
        self.relabel(cx);
        let focused = self.rows.focused(window);
        let model = self.feed.model().clone();
        let s = cx.theme().space;
        let first_row = (!self.rows.is_empty()).then(|| self.rows.handle(0));
        let bar = div().flex().flex_none().px(s.s4).py(s.s3).child(
            div()
                .flex_1()
                .min_w_0()
                .on_action(move |_: &MoveDown, window, cx| {
                    // ↓ in the field goes on to the rows.
                    if let Some(first) = &first_row {
                        window.focus(first, cx);
                    }
                })
                .child(FormField::text("browse-field", &self.field).layout(FieldLayout::Hidden)),
        );
        div()
            .id("browse-screen")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.body(&model, focused, cx)),
            )
            .children(self.menu.render())
    }
}
