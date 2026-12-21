//! The channel browser (slice 5.2; the main pane's "Browse channels", the workspace menu's):
//! a search field over every channel you may see in the workspace, as a list box (one Tab
//! stop, ↑ ↓; ↓ from the field). Each row says what the channel is, how many are in it and
//! its topic; its action (on hover, in its menu on right-click or Shift+F10, and Enter on a row
//! you aren't in) joins it, shows a hidden one, leaves or hides it, disabled with the reason
//! where it can't (the default channel). Enter on a channel in your sidebar opens it.
//!
//! The search is the server's (`conversation.browse_channels`, reply-only): asked as the field
//! changes (empty: every channel), its answer kept here.

use gpui::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, MouseButton,
    MouseDownEvent, Pixels, Point, Subscription,
};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::Glyph;
use kizuna_client_view::Window as RowWindow;
use kizuna_client_view::channels::words::{BROWSE_LIST, BROWSE_SEARCH, CHANNEL_ACTIONS};
use kizuna_client_view::channels::{BrowseArgs, BrowseModel, BrowseRow, BrowseState, RowAction};
use kizuna_session::{
    ChannelId, CommandId, ConversationReply, Feed, Intent, Outcome, Reply, Session, SessionEvent,
    WorkspaceId, rendered,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ChannelKind, RowKind, RowRole, list_item};
use kizuna_ui_kit::menu::{self as kit_menu, Menu, item};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, screen_error, skeleton};
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::{OpenContextMenu, TextEditorEvent};

use crate::names::BROWSE_VIEW;
use crate::{ChannelDialogs, ChannelsEvent};

/// The channel browser of one workspace.
pub struct BrowseScreen {
    session: Entity<Session>,
    dialogs: Entity<ChannelDialogs>,
    workspace: WorkspaceId,
    args: BrowseArgs,
    feed: Feed<BrowseModel>,
    field: Entity<TextField>,
    rows: RovingList,
    labelled: Option<u64>,
    /// The search on its way.
    asked: Option<CommandId>,
    /// Joins, leaves, hides on their way.
    pending: Vec<(CommandId, ChannelId)>,
    /// A row's menu while open, the focused row's bounds (Shift+F10 opens it under the row),
    /// and the screen's own focus (where the menu gives it back if its row is gone).
    menu: Slot<Menu>,
    row_bounds: TriggerBounds,
    root: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// The icon of a row's `action`.
const fn icon_of(action: RowAction) -> Icon {
    match action {
        RowAction::Join => Icon::Plus,
        RowAction::Leave => Icon::Logout,
        RowAction::Hide => Icon::EyeOff,
        RowAction::Show => Icon::Eye,
    }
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
            cx.subscribe(&editor, |s: &mut Self, _, event: &TextEditorEvent, cx| {
                if *event == TextEditorEvent::Changed {
                    s.search(cx);
                }
            }),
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
            labelled: None,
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

    /// Asks for the channels matching the field (all, while it is empty).
    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.field.read(cx).editor().read(cx).editor().plain_text();
        let query = query.trim().to_owned();
        let search = ConversationIntent::BrowseChannels {
            workspace: self.workspace,
            query: query.clone(),
        };
        self.args.query = query;
        self.args.failed = None;
        match self.intent(search, cx) {
            Outcome::Sent(id) => self.asked = Some(id),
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
        if self.asked != Some(*id) {
            return;
        }
        self.asked = None;
        match result {
            Ok(Reply::Conversation(ConversationReply::Browsed { channels, .. })) => {
                self.args.found = Some(channels.clone());
            }
            Ok(_) => {}
            Err(error) => self.args.failed = Some(error.message().to_owned()),
        }
        self.set_args(cx);
    }

    /// `row`'s action: join, show, hide or leave (a private one asks first).
    fn act(&mut self, row: &BrowseRow, window: &mut Window, cx: &mut Context<Self>) {
        let channel = row.id;
        let intent = match row.action {
            Some(RowAction::Join) => ConversationIntent::JoinChannel { channel },
            Some(RowAction::Show) => ConversationIntent::HideChannel {
                channel,
                hidden: false,
            },
            Some(RowAction::Hide) => ConversationIntent::HideChannel {
                channel,
                hidden: true,
            },
            Some(RowAction::Leave) if row.private => {
                let workspace = self.workspace;
                self.dialogs
                    .update(cx, |d, cx| d.leave(workspace, channel, window, cx));
                return;
            }
            Some(RowAction::Leave) => ConversationIntent::LeaveChannel { channel },
            None => return,
        };
        if let Outcome::Sent(id) = self.intent(intent, cx) {
            self.pending.push((id, channel));
            self.args.busy.push(channel);
            self.set_args(cx);
        }
    }

    /// A row pressed (or Enter): open a channel in your sidebar, else its action.
    fn pressed(&mut self, row: &BrowseRow, window: &mut Window, cx: &mut Context<Self>) {
        if row.opens {
            cx.emit(ChannelsEvent::Open {
                workspace: self.workspace,
                channel: row.id,
            });
        } else if matches!(row.action, Some(RowAction::Join | RowAction::Show)) {
            self.act(row, window, cx);
        }
    }

    /// Row `index`'s menu (its action, disabled with the reason where it can't be done), at
    /// `at` (the pointer) or under the focused row.
    fn open_menu(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.feed.model().rows.get(index).cloned() else {
            return;
        };
        let Some(action) = row.action else { return };
        let screen = cx.weak_entity();
        let name = format!("{CHANNEL_ACTIONS}: #{}", row.name);
        let choice = row.action_choice;
        let acting = row.clone();
        let entry = item("browse-menu-action", action.label())
            .icon(icon_of(action))
            .disabled(!choice.enabled || row.busy)
            .on_choose(move |window, cx| {
                let (screen, acting) = (screen.clone(), acting.clone());
                // Once the menu has closed (a private channel's Leave asks first).
                window.defer(cx, move |window, cx| {
                    screen.update(cx, |s, cx| s.act(&acting, window, cx)).ok();
                });
            });
        let entry = match choice.reason {
            Some(why) => entry.reason(why),
            None => entry,
        };
        let entries = vec![entry.entry()];
        let place = match at {
            Some(at) => kit_menu::at_pointer(at),
            None => kit_menu::below(self.row_bounds.get()),
        };
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx).context(),
            window,
            cx,
        );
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
                    .child(item)
                    .children((focused == Some(i)).then(|| self.row_bounds.track())),
            );
        }
        let list = focus::roving(list, Axis::Vertical, rows_of, |_, _, _, _| {}, cx);
        div()
            .flex_1()
            .min_h_0()
            .child(scroll_area("browse-scroll").child(list))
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
                .child(self.field.clone()),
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
