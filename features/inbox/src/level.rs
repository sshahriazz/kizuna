//! The channel header's Notifications button (docs/04 §9.5 "Channel header": `bell`, `bell-off`
//! while muted, opening the level menu; it swings on unmute, §8.6): the open channel's level
//! as a menu of choices (Use default with what that is now, All new messages, Mentions and
//! direct messages, Nothing), then Notification settings. Choosing one sets it at once; the
//! bell follows what the server applied.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use kizuna_client_core::backend::{ChannelId, Level, WorkspaceId};
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::levels::{self, LevelsModel};
use kizuna_client_view::inbox::words;
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{IconButtonSize, Popup, icon_button};
use kizuna_ui_kit::icon::{Icon, IconMoment};
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, item, separator};
use kizuna_ui_kit::motion::MomentPlayer;
use kizuna_ui_kit::overlay::{Dialog, Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;

use crate::clock::Clock;
use crate::names::LEVEL_VIEW;
use crate::settings;

/// The menu's "Notification settings…": opens the settings dialog.
type OpenSettings = Rc<dyn Fn(&mut Window, &mut App)>;

/// The Notifications button of the open channel. Make it with `cx.new` and
/// [`LevelButton::new`]; tell it the channel with [`LevelButton::set_channel`].
pub struct LevelButton {
    session: Entity<Session>,
    /// The open channel's level (none while no channel is open).
    feed: Option<Feed<LevelsModel>>,
    focus: FocusHandle,
    bounds: TriggerBounds,
    bell: Entity<IconMoment>,
    /// Whether the bell shows muted (it swings when that ends).
    muted: bool,
    menu: Slot<Menu>,
    pub(crate) dialog: Slot<Dialog>,
}

fn feed(button: &mut LevelButton) -> &mut Feed<LevelsModel> {
    match &mut button.feed {
        Some(feed) => feed,
        None => unreachable!("only observed while a channel is open"),
    }
}

/// The bell at the header button's size, muted or not, still.
fn bell(muted: bool) -> IconMoment {
    IconMoment::new(Icon::Bell, MomentPlayer::new())
        .icon_size(IconButtonSize::Default.icon())
        .muted(muted)
}

fn dialog(button: &mut LevelButton) -> &mut Slot<Dialog> {
    &mut button.dialog
}

impl LevelButton {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let bell = cx.new(|_| bell(false));
        Self {
            session,
            feed: None,
            menu: Slot::new(&focus),
            dialog: Slot::new(&focus),
            focus,
            bounds: TriggerBounds::new(),
            bell,
            muted: false,
        }
    }

    /// The open channel (of `workspace`; `None`: a DM), or none.
    pub fn set_channel(
        &mut self,
        channel: Option<(ChannelId, Option<WorkspaceId>)>,
        cx: &mut Context<Self>,
    ) {
        let Some((channel, workspace)) = channel else {
            if self.feed.take().is_some() {
                cx.notify();
            }
            return;
        };
        let args = levels::channel(channel, workspace, Clock::current(cx).minute());
        let changed = self
            .feed
            .as_ref()
            .is_none_or(|f| f.memo().args().scope != args.scope);
        match &mut self.feed {
            Some(f) => f.set_args(args, feed, cx),
            None => self.feed = Some(Feed::new(&self.session, args, feed, cx)),
        }
        if changed {
            // Another channel's bell starts as it is: it swings only when this one unmutes.
            let muted = self.model().is_some_and(|m| m.muted);
            self.muted = muted;
            self.bell = cx.new(|_| bell(muted));
            cx.notify();
        }
    }

    /// The level model, while a channel is open (tests).
    #[must_use]
    pub fn model(&self) -> Option<&LevelsModel> {
        self.feed.as_ref().map(Feed::model)
    }

    /// Sets the channel's level.
    fn choose(&self, level: Level, cx: &mut Context<Self>) {
        let Some(model) = self.model() else {
            return;
        };
        let prefs = levels::change(model.scope, level);
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs }),
                cx,
            );
        });
    }

    /// Opens the level menu under the button.
    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(model) = self.model().cloned() else {
            return;
        };
        let me = cx.weak_entity();
        let mut entries: Vec<MenuEntry> = model
            .options
            .iter()
            .enumerate()
            .map(|(i, option)| {
                let (me, level) = (me.clone(), option.level);
                let row = item(format!("level-{i}"), option.label)
                    .chosen(option.chosen)
                    .on_choose(move |_, cx| {
                        let _ = me.update(cx, |b, cx| b.choose(level, cx));
                    });
                match option.detail {
                    Some(detail) => row.detail(detail).entry(),
                    None => row.entry(),
                }
            })
            .collect();
        let settings: OpenSettings = Rc::new(move |window, cx| {
            let _ = me.update(cx, |b, cx| settings::open(b, dialog, window, cx));
        });
        entries.push(separator());
        entries.push(
            item("level-settings", words::NOTIFICATION_SETTINGS)
                .icon(Icon::Settings)
                .on_choose(move |window, cx| settings(window, cx))
                .entry(),
        );
        let place = menu::below(self.bounds.get());
        self.menu.open(
            Kind::Menu,
            |b: &mut Self| &mut b.menu,
            move |window, cx| Menu::new(words::NOTIFICATIONS, entries, place, window, cx),
            window,
            cx,
        );
    }
}

impl Render for LevelButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(LEVEL_VIEW, cx);
        let muted = self.model().is_some_and(|m| m.muted);
        if muted != self.muted {
            // Muted: bell-off at once; unmuted: the bell swings back.
            self.muted = muted;
            self.bell.update(cx, |bell, cx| bell.set_muted(muted, cx));
        }
        let open = self.feed.is_some();
        let button = icon_button("header-notifications", Icon::Bell, words::NOTIFICATIONS)
            .moment(self.bell.clone())
            .popup(Popup::Menu)
            .expanded(self.menu.is_open())
            .focusable(&self.focus)
            .disabled(!open)
            .on_click(cx.listener(|b, _, window, cx| b.open_menu(window, cx)));
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(self.bounds.track())
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
