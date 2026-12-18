//! The sidebar's head (docs/04 §9.5 "Sidebar header"): the open workspace's name, the whole
//! head the workspace menu's button (Enter, Space or a click opens it under the head; Esc
//! closes it and focus comes back). Its own view, so a menu or dialog opening redraws it
//! alone, never the sidebar's rows. A workspace made or joined on "Create a workspace" lands
//! focus here, on its head ([`Arrived`]).

use gpui::{Context, Entity, EventEmitter, FocusHandle, Global, Subscription};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::workspaces::failure::sent;
use kizuna_client_view::workspaces::menu::{
    self, BROWSE, CREATE_CATEGORY, CREATE_CHANNEL, INVITE, LEAVE, MenuAction, NOTIFICATIONS,
    NOTIFICATIONS_SOON, SETTINGS, WorkspaceMenuArgs, WorkspaceMenuModel,
};
use kizuna_session::{
    CommandId, Feed, Intent, Observed, Session, SessionEvent, Topic, WorkspaceId, observe_topic,
    rendered,
};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self as kit_menu, Menu, MenuEntry, item, separator};
use kizuna_ui_kit::overlay::{Dialog, Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shell::workspace_head;

use crate::invite::{InviteEvent, InviteView};
use crate::leave::Leaving;
use crate::names::HEAD_VIEW;

/// Set as "Create a workspace" opens the workspace it made or joined: its form's button is
/// gone, so focus lands on the head, which names the workspace now open.
pub(crate) struct Arrived;

impl Global for Arrived {}

/// What the workspace menu asks of the app (S14: the channel feature's
/// dialogs and browser, which the app wires in).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadEvent {
    CreateChannel,
    CreateCategory,
    BrowseChannels,
}

/// The sidebar's head and the overlays it opens.
pub struct SidebarHead {
    pub(crate) session: Entity<Session>,
    pub(crate) feed: Feed<WorkspaceMenuModel>,
    button: FocusHandle,
    /// The head's own (not a Tab stop), always drawn: where focus goes as a dialog closes
    /// with the button gone (the last workspace left).
    root: FocusHandle,
    /// A workspace arrived: focus the button as the head next draws.
    focus_wanted: bool,
    bounds: TriggerBounds,
    menu: Slot<Menu>,
    pub(crate) dialog: Slot<Dialog>,
    /// The workspace your rights were last asked for (once each), and the ask on its way;
    /// a failed ask is forgotten, so the next change asks again.
    asked: Option<WorkspaceId>,
    asking: Option<CommandId>,
    /// The leave on its way, and what failed.
    pub(crate) leaving: Leaving,
    /// The invite dialog's content, while it is open.
    pub(crate) invite: Option<Entity<InviteView>>,
    _subscriptions: Vec<Subscription>,
    _observed: Observed,
}

impl EventEmitter<HeadEvent> for SidebarHead {}

fn feed(head: &mut SidebarHead) -> &mut Feed<WorkspaceMenuModel> {
    &mut head.feed
}

impl SidebarHead {
    /// The head for `workspace` (none open yet: an empty bar of the same height).
    pub fn new(
        session: Entity<Session>,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) -> Self {
        let button = cx.focus_handle().tab_stop(true);
        let root = cx.focus_handle();
        let replies = cx.subscribe(&session, |head, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, result) = event {
                if head.asking == Some(*id) {
                    head.asking = None;
                    if result.is_err() {
                        head.asked = None;
                    }
                }
                head.leave_answered(*id, result, cx);
            }
        });
        let arrived = cx.observe_global::<Arrived>(|head, cx| {
            head.focus_wanted = true;
            cx.notify();
        });
        // The list arriving (or changing) may make the workspace known: ask for your rights
        // then, after the model is rebuilt.
        let observed = observe_topic(&session, Topic::Workspaces, cx, |_: &mut Self, _, cx| {
            let head = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = head.update(cx, |head, cx| head.ask_permissions(cx));
            });
        });
        let args = WorkspaceMenuArgs { workspace };
        let mut head = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            menu: Slot::new(&button),
            dialog: Slot::new(&root),
            bounds: TriggerBounds::new(),
            button,
            root,
            focus_wanted: false,
            asked: None,
            asking: None,
            leaving: Leaving::default(),
            invite: None,
            _subscriptions: vec![replies, arrived],
            _observed: observed,
        };
        head.ask_permissions(cx);
        head
    }

    /// The open workspace changed (the sidebar follows the shell's).
    pub fn set_workspace(&mut self, workspace: Option<WorkspaceId>, cx: &mut Context<Self>) {
        self.feed
            .set_args(WorkspaceMenuArgs { workspace }, feed, cx);
        self.ask_permissions(cx);
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &WorkspaceMenuModel {
        self.feed.model()
    }

    /// The head's Tab stop (the shell's focus, tests).
    #[must_use]
    pub const fn button(&self) -> &FocusHandle {
        &self.button
    }

    /// Your rights in the open workspace, asked once: Invite people and Leave workspace say
    /// what you may do.
    fn ask_permissions(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let Some(workspace) = model.workspace.filter(|_| model.ask_permissions) else {
            return;
        };
        if self.asked == Some(workspace) {
            return;
        }
        self.asked = Some(workspace);
        let intent = Intent::Access(AccessIntent::FetchPermissions { workspace });
        let outcome = self.session.update(cx, |s, cx| s.handle(intent, cx));
        match sent(&outcome) {
            Ok(id) => self.asking = id,
            Err(_) => self.asked = None,
        }
    }

    /// The workspace menu, under the head.
    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        if !model.is_open() {
            return;
        }
        let this = cx.weak_entity();
        // An item that opens a dialog waits for the menu to close (focus back on the head),
        // so the dialog gives focus back to the head too.
        let opens = move |open: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let this = this.clone();
                window.defer(cx, move |window, cx| {
                    this.update(cx, |head, cx| open(head, window, cx)).ok();
                });
            }
        };
        let soon =
            |id: &'static str, label: &'static str, icon: Option<Icon>, why: &'static str| {
                let row = item(id, label).disabled(true).reason(why);
                match icon {
                    Some(icon) => row.icon(icon).entry(),
                    None => row.entry(),
                }
            };
        let invite = item("workspace-menu-invite", INVITE)
            .icon(Icon::UserPlus)
            .disabled(!model.invite.enabled)
            .on_choose(opens(Self::open_invite));
        let invite = match model.invite.reason {
            Some(why) => invite.reason(why),
            None => invite,
        };
        let leave = item("workspace-menu-leave", LEAVE)
            .icon(Icon::Logout)
            .destructive()
            .disabled(!model.leave.enabled)
            .on_choose(opens(Self::open_leave));
        let leave = match model.leave.reason {
            Some(why) => leave.reason(why),
            None => leave,
        };
        // An item the app answers (S14): emitted once the menu closed.
        let asks = {
            let this = cx.weak_entity();
            move |id: &'static str, label: &'static str, ask: HeadEvent, may: &MenuAction| {
                let this = this.clone();
                let row = item(id, label)
                    .disabled(!may.enabled)
                    .on_choose(move |window, cx| {
                        let this = this.clone();
                        window.defer(cx, move |_, cx| {
                            this.update(cx, |_, cx| cx.emit(ask)).ok();
                        });
                    });
                match &may.reason {
                    Some(why) => row.reason(why.clone()),
                    None => row,
                }
            }
        };
        let entries: Vec<MenuEntry> = vec![
            invite.entry(),
            asks(
                "workspace-menu-channel",
                CREATE_CHANNEL,
                HeadEvent::CreateChannel,
                &model.create_channel,
            )
            .icon(Icon::Hash)
            .entry(),
            asks(
                "workspace-menu-category",
                CREATE_CATEGORY,
                HeadEvent::CreateCategory,
                &model.create_category,
            )
            .entry(),
            asks(
                "workspace-menu-browse",
                BROWSE,
                HeadEvent::BrowseChannels,
                &MenuAction {
                    enabled: true,
                    reason: None,
                },
            )
            .icon(Icon::Search)
            .entry(),
            separator(),
            // Workspace settings (S18): the app opens them, once the menu has closed and
            // focus is back on the head (so they give focus back here as they close).
            item("workspace-menu-settings", SETTINGS)
                .icon(Icon::Settings)
                .on_choose(|window, cx| {
                    window.defer(cx, |window, cx| {
                        window.dispatch_action(Box::new(crate::OpenWorkspaceSettings), cx);
                    });
                })
                .entry(),
            soon(
                "workspace-menu-notifications",
                NOTIFICATIONS,
                Some(Icon::Bell),
                NOTIFICATIONS_SOON,
            ),
            separator(),
            leave.entry(),
        ];
        let place = kit_menu::below(self.bounds.get());
        self.menu.open(
            Kind::Menu,
            |head: &mut Self| &mut head.menu,
            move |window, cx| Menu::new(menu::MENU, entries, place, window, cx),
            window,
            cx,
        );
    }

    /// Invite people: the dialog with the link and the people search.
    fn open_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let (Some(workspace), Some(kind)) = (model.workspace, model.kind) else {
            return;
        };
        let session = self.session.clone();
        let view = cx.new(|cx| InviteView::new(session, workspace, kind, window, cx));
        let dialog = crate::invite::dialog(&view, &mut self.dialog, window, cx);
        let sub = cx.subscribe(&view, move |head, _, event: &InviteEvent, cx| {
            let close = matches!(event, InviteEvent::Sent(_));
            if let InviteEvent::Sent(summary) = event {
                let summary = summary.clone();
                head.session
                    .update(cx, |s, cx| s.announce(summary, false, cx));
            }
            dialog.update(cx, |d, cx| d.finish(close, cx));
        });
        self.dialog.keep(sub);
        self.invite = Some(view);
    }
}

impl Render for SidebarHead {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(HEAD_VIEW, cx);
        if std::mem::take(&mut self.focus_wanted) {
            window.focus(&self.button, cx);
        }
        let model = self.feed.model();
        let theme = cx.theme().clone();
        let head = if model.is_open() {
            workspace_head(
                "sidebar-workspace",
                model.name.clone(),
                model.a11y_label.clone(),
                2,
            )
            .focusable(&self.button)
            .expanded(self.menu.is_open())
            .on_click(cx.listener(|head, _, window, cx| head.open_menu(window, cx)))
            .into_any_element()
        } else {
            // Nothing open yet: the bar keeps its height.
            div()
                .flex_none()
                .h(theme.layout.header)
                .border_b(theme.line.divider)
                .border_color(theme.colors.border_subtle)
                .into_any_element()
        };
        div()
            .relative()
            .flex_none()
            .track_focus(&self.root)
            .child(head)
            .child(self.bounds.track())
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
