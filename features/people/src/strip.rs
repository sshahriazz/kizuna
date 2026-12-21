//! The account strip (docs/04 §9.5 "Account strip"): your avatar at `size-avatar-row` with the
//! presence others see, your name in `label` over your status (or your presence) in `small`
//! `text-muted`. The avatar is a menu button: it opens the presence picker (§9.9 "Presence
//! picker"; the sample's "Your account").
//!
//! **On the rail** ([`AccountStrip::on_rail`]): while the sidebar is hidden (collapsed, or a
//! compact window's), your avatar moves to the foot of the rail (§9.5), alone, at
//! `size-avatar-32` on `bg-rail`: the same avatar button and the same picker (status, profile,
//! settings, sign out), opening beside it.
//!
//! Its own view, so a change to your presence or status redraws it alone. It watches your own
//! presence (offline while the app isn't connected) and wakes when your status clears or do
//! not disturb ends.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, SharedString, Styled as _, Task, Window, div, px,
};
use kizuna_client_core::backend::{CustomStatus, PersonId, PresenceChange, PresenceState};
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::people::times::tomorrow;
use kizuna_client_view::people::{AccountArgs, AccountModel, Chosen, words as w};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, Presence, avatar_button};
use kizuna_ui_kit::button::Popup;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, item, separator};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{self, Emphasis, muted};

use crate::clock::Clock;
use crate::host::{PeopleEvent, PeopleHost};
use crate::names::{RAIL_ACCOUNT_VIEW, STRIP_VIEW};
use crate::{presence, words};

/// The watcher name of your own presence.
const WATCH: &str = "account-strip";
/// Milliseconds in a minute and an hour.
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;

/// The account strip. Make it with `cx.new` and [`AccountStrip::new`].
pub struct AccountStrip {
    session: Entity<Session>,
    host: Entity<PeopleHost>,
    feed: Feed<AccountModel>,
    button: FocusHandle,
    at: TriggerBounds,
    menu: Slot<Menu>,
    /// Whose presence is watched (you, once known).
    watching: Option<PersonId>,
    /// How tall it drew last, measured as it draws: the sidebar keeps it a cached region of
    /// this height (a cached view is laid out from its style alone, so without a height it
    /// would get none).
    height: Rc<Cell<Pixels>>,
    /// Drawn at the foot of the rail: the avatar alone.
    on_rail: bool,
    _wake: Task<()>,
}

fn feed(strip: &mut AccountStrip) -> &mut Feed<AccountModel> {
    &mut strip.feed
}

impl AccountStrip {
    pub fn new(session: Entity<Session>, host: Entity<PeopleHost>, cx: &mut Context<Self>) -> Self {
        let clock = Clock::current(cx);
        let args = AccountArgs {
            now_ms: clock.now_ms(),
            calendar: clock.calendar().clone(),
        };
        let button = cx.focus_handle().tab_stop(true);
        let mut strip = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            host,
            menu: Slot::new(&button),
            button,
            at: TriggerBounds::new(),
            watching: None,
            height: Rc::new(Cell::new(px(0.))),
            on_rail: false,
            _wake: wake(cx),
        };
        strip.watch(cx);
        strip
    }

    /// Your avatar alone, for the foot of the rail while the sidebar is hidden (§9.5).
    pub fn on_rail(
        session: Entity<Session>,
        host: Entity<PeopleHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            on_rail: true,
            ..Self::new(session, host, cx)
        }
    }

    /// How tall it drew last (zero before it first drew): the host keeps it a cached region
    /// of this height.
    #[must_use]
    pub fn height(&self) -> Pixels {
        self.height.get()
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> &AccountModel {
        self.feed.model()
    }

    /// The avatar button's focus (tests, the shell's F6 order).
    #[must_use]
    pub fn focus(&self) -> &FocusHandle {
        &self.button
    }

    /// Hands the engine `intent`.
    fn intent(&self, intent: Intent, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// Watches your presence once you are known (again if someone else signs in).
    fn watch(&mut self, cx: &mut Context<Self>) {
        let me = self.feed.model().me;
        if self.watching == me {
            return;
        }
        self.watching = me;
        let people = me.into_iter().collect();
        self.intent(
            Intent::Identity(IdentityIntent::WatchPresenceFor {
                watcher: WATCH,
                people,
            }),
            cx,
        );
    }

    /// Your presence becomes `change`.
    fn set(&self, change: PresenceChange, cx: &mut Context<Self>) {
        self.intent(Intent::Identity(IdentityIntent::SetPresence { change }), cx);
    }

    /// Do not disturb until `until_ms` (`None`: until you turn it off).
    fn dnd(&self, until_ms: Option<i64>, cx: &mut Context<Self>) {
        self.set(
            PresenceChange {
                state: Some(PresenceState::Dnd),
                dnd_until_ms: until_ms,
                invisible: Some(false),
                away: None,
            },
            cx,
        );
    }

    /// Your status cleared.
    fn clear_status(&self, cx: &mut Context<Self>) {
        let now_ms = Clock::current(cx).now_ms();
        self.intent(
            Intent::Identity(IdentityIntent::SetStatus {
                status: CustomStatus::default(),
                now_ms,
            }),
            cx,
        );
    }

    /// Opens the presence picker above or below the avatar.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.entries(cx);
        // On the rail, beside the avatar (it is at the window's foot); in the strip, under it.
        let place = if self.on_rail {
            menu::after(self.at.get())
        } else {
            menu::below(self.at.get())
        };
        self.menu.open(
            Kind::Menu,
            |strip: &mut Self| &mut strip.menu,
            move |window, cx| Menu::new(w::YOUR_ACCOUNT, entries, place, window, cx),
            window,
            cx,
        );
    }

    /// The picker's rows (docs/04 §9.9 "Presence picker"; the sample's do not disturb times
    /// and "View profile").
    fn entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let m = self.feed.model().clone();
        let offers = self.host.read(cx).offers();
        let me = cx.weak_entity();
        // What a row does: `f` on the strip.
        let does = |f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let me = me.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |strip, cx| f(strip, window, cx));
            }
        };
        let state = |row: Chosen| m.chosen == Some(row);
        let dnd_for = |id: &'static str, label: &'static str, until: Until| {
            let me = me.clone();
            item(id, label)
                .on_choose(move |_, cx| {
                    let clock = Clock::current(cx);
                    let at = until(clock.now_ms(), &clock);
                    let _ = me.update(cx, |strip, cx| strip.dnd(at, cx));
                })
                .entry()
        };
        let mut entries = vec![
            item("presence-online", w::ONLINE)
                .presence(Presence::Online)
                .detail(w::ONLINE_DETAIL)
                .chosen(state(Chosen::Online))
                .on_choose(does(|s, _, cx| s.set(choice(PresenceState::Online), cx)))
                .entry(),
            item("presence-away", w::AWAY)
                .presence(Presence::Idle)
                .detail(w::AWAY_DETAIL)
                .chosen(state(Chosen::Away))
                .on_choose(does(|s, _, cx| s.set(choice(PresenceState::Idle), cx)))
                .entry(),
            item("presence-dnd", w::DND)
                .presence(Presence::DoNotDisturb)
                .detail(m.dnd_detail.clone())
                .chosen(state(Chosen::Dnd))
                .submenu([
                    dnd_for("dnd-30m", w::FOR_30_MINUTES, |now, _| {
                        Some(now + 30 * MINUTE_MS)
                    }),
                    dnd_for("dnd-1h", w::FOR_1_HOUR, |now, _| Some(now + HOUR_MS)),
                    // Tomorrow at nine, on your calendar. Not in docs/04 yet: the hour.
                    dnd_for("dnd-tomorrow", w::UNTIL_TOMORROW, |now, clock| {
                        Some(tomorrow(clock.calendar(), now) + 9 * HOUR_MS)
                    }),
                    dnd_for("dnd-off", w::UNTIL_TURNED_OFF, |_, _| None),
                ])
                .entry(),
            item("presence-offline", w::APPEAR_OFFLINE)
                .presence(Presence::Offline)
                .detail(w::APPEAR_OFFLINE_DETAIL)
                .chosen(state(Chosen::AppearOffline))
                .on_choose(does(|s, _, cx| {
                    s.set(
                        PresenceChange {
                            invisible: Some(true),
                            ..PresenceChange::default()
                        },
                        cx,
                    );
                }))
                .entry(),
        ];
        let (label, detail) = match &m.status {
            Some((emoji, text)) => (w::EDIT_STATUS, Some(w::status_line(emoji, text))),
            None => (w::SET_A_STATUS, None),
        };
        let mut status =
            item("status-edit", label)
                .icon(Icon::Smile)
                .on_choose(does(|s, window, cx| {
                    s.host.update(cx, |host, cx| host.edit_status(window, cx));
                }));
        if let Some(detail) = detail {
            status = status.detail(detail);
        }
        entries.push(status.entry());
        if m.status.is_some() {
            entries.push(
                item("status-clear", w::CLEAR_STATUS)
                    .icon(Icon::X)
                    .on_choose(does(|s, _, cx| s.clear_status(cx)))
                    .entry(),
            );
        }
        entries.extend([
            item("dnd-schedule", w::DND_SCHEDULE)
                .icon(Icon::Calendar)
                .disabled(!offers.dnd_schedule)
                .reason(words::DND_SCHEDULE_SOON)
                .on_choose(does(|s, window, cx| {
                    s.ask(PeopleEvent::DndSchedule, window, cx)
                }))
                .entry(),
            item("view-profile", w::VIEW_PROFILE)
                .icon(Icon::User)
                .on_choose(does(|s, window, cx| {
                    if let Some(person) = s.feed.model().me {
                        let event = PeopleEvent::FullProfile {
                            person,
                            workspace: None,
                        };
                        s.ask(event, window, cx);
                    }
                }))
                .entry(),
            separator(),
            item("settings", w::SETTINGS)
                .icon(Icon::Settings)
                .disabled(!offers.settings)
                .reason(words::SETTINGS_SOON)
                .on_choose(does(|s, window, cx| {
                    s.ask(PeopleEvent::Settings, window, cx)
                }))
                .entry(),
            item("sign-out", w::SIGN_OUT)
                .icon(Icon::Logout)
                .on_choose(does(|s, window, cx| {
                    s.ask(PeopleEvent::SignOut, window, cx)
                }))
                .entry(),
        ]);
        entries
    }

    /// Asks the shell for `event` through the host.
    fn ask(&mut self, event: PeopleEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.ask(event, window, cx));
    }
}

/// When do not disturb ends, from now (Unix ms) on the clock's calendar.
type Until = fn(i64, &Clock) -> Option<i64>;

/// Online or Away, chosen: no longer appearing offline.
fn choice(state: PresenceState) -> PresenceChange {
    PresenceChange {
        state: Some(state),
        dnd_until_ms: None,
        invisible: Some(false),
        away: None,
    }
}

/// Wakes when your status clears or do not disturb ends, and each minute.
fn wake(cx: &mut Context<AccountStrip>) -> Task<()> {
    cx.spawn(async move |strip, cx| {
        loop {
            let wait = strip.update(cx, |strip, cx| {
                Clock::current(cx).until(strip.feed.model().wake_at_ms)
            });
            let Ok(wait) = wait else { return };
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let turned = strip.update(cx, |strip, cx| {
                let mut args = strip.feed.memo().args().clone();
                args.now_ms = Clock::current(cx).now_ms();
                strip.feed.set_args(args, feed, cx);
            });
            if turned.is_err() {
                return;
            }
        }
    })
}

impl Render for AccountStrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(
            if self.on_rail {
                RAIL_ACCOUNT_VIEW
            } else {
                STRIP_VIEW
            },
            cx,
        );
        self.watch(cx);
        let m = self.feed.model().clone();
        let id = m.me.map(|p| p.to_string()).unwrap_or_default();
        let person = Person::new(&id, m.name.clone()).you();
        let shown = presence(m.shown);
        let label: SharedString = m.button_label().into();
        let (id, size, ground) = if self.on_rail {
            ("rail-account-button", AvatarSize::S32, Ground::Rail)
        } else {
            ("account-button", AvatarSize::Row, Ground::Sidebar)
        };
        let button = avatar_button(id, &person)
            .avatar_size(size)
            .presence(shown)
            .on(ground)
            .label(label)
            .popup(Popup::Menu)
            .expanded(self.menu.is_open())
            .focusable(&self.button)
            .on_click(cx.listener(|strip, _, window, cx| strip.open(window, cx)));
        let theme = cx.theme().clone();
        let (c, s) = (&theme.colors, &theme.space);
        if self.on_rail {
            return div()
                .id("rail-account")
                .debug_selector(|| "rail-account".into())
                .relative()
                .w_full()
                .flex_none()
                .flex()
                .justify_center()
                .py(s.s3)
                .child(
                    div()
                        .relative()
                        .debug_selector(|| "rail-account-button".into())
                        .child(button)
                        .child(self.at.track()),
                )
                .children(self.menu.render())
                .child(a11y::measure(&self.height))
                .into_any_element();
        }
        div()
            .id("account-strip")
            .debug_selector(|| "account-strip".into())
            .relative()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(s.s2_5)
            .px(s.s3_5)
            .py(s.s2_5)
            .border_t(theme.line.divider)
            .border_color(c.border_subtle)
            .child(div().relative().child(button).child(self.at.track()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(text::name(m.name.clone(), Emphasis::Normal).truncate())
                    .child(muted(m.line.clone()).truncate()),
            )
            .children(self.menu.render())
            // Taller or shorter (text size, a status line): the sidebar follows next frame.
            .child(a11y::measure(&self.height))
            .into_any_element()
    }
}
