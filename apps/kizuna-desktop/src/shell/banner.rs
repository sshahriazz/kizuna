//! The connection banner (docs/04 §9.5 "Connection banner"), across the top of the main area
//! while the connection is down: "You're offline…" with Reconnect now, "Reconnecting…", or
//! "Can't connect to the server…" with Retry (owner D13). Under it, while this device's saved
//! copy can't be opened (its key gone from the keychain, or the file unreadable: G84), a
//! warning banner with Start fresh, which asks first (an alert dialog, docs/04 §9.9): the copy
//! is never wiped unless the person chooses it. Its own small view, so the connection's round
//! trip (which it doesn't show) never redraws it.

use gpui::{Context, Entity, FocusHandle, Subscription};
use kizuna_client_view::BannerModel;
use kizuna_client_view::shell::LinkBanner;
use kizuna_session::{Feed, Session, SessionEvent, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{Connection, banner, connection_banner};

use super::names;

/// What the banner says while the saved copy can't be opened (docs/04 §9.5): what it means
/// for the person, whatever the reason (a missing key or an unreadable file).
pub const LOCAL_LOST_MESSAGE: &str = "Kizuna can't open what it saved on this device, so new messages are kept only while it's open.";

/// Its action, which asks first: wipes the copy that can't be opened and starts a new one.
pub const START_FRESH: &str = "Start fresh";

/// The question Start fresh asks (docs/04 §12.2: the danger button named by its verb).
pub const START_FRESH_TITLE: &str = "Start fresh?";
pub const START_FRESH_BODY: &str = "Messages waiting to send on this device are deleted.";
pub const CANCEL: &str = "Cancel";

pub struct Banner {
    session: Entity<Session>,
    model: Feed<BannerModel>,
    reconnect: FocusHandle,
    start_fresh: FocusHandle,
    /// The banner's own (not a Tab stop), always drawn: where focus goes as the dialog closes
    /// if Start fresh is gone by then.
    root: FocusHandle,
    dialog: Slot<Dialog>,
    _local: Subscription,
}

fn model(banner: &mut Banner) -> &mut Feed<BannerModel> {
    &mut banner.model
}

impl Banner {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let model = Feed::new(&session, (), model, cx);
        let local = cx.subscribe(&session, |_, _, event: &SessionEvent, cx| {
            if *event == SessionEvent::LocalLost {
                cx.notify();
            }
        });
        let root = cx.focus_handle();
        Self {
            session,
            model,
            reconnect: cx.focus_handle().tab_stop(true),
            start_fresh: cx.focus_handle().tab_stop(true),
            dialog: Slot::new(&root),
            root,
            _local: local,
        }
    }

    /// Start fresh pressed: asks first, focus on Cancel.
    fn ask_to_start_fresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        self.dialog.open(
            Kind::Dialog,
            |banner: &mut Self| &mut banner.dialog,
            move |_, cx| {
                Dialog::new(START_FRESH_TITLE, cx)
                    .alert()
                    .body(|_, _| {
                        a11y::text("start-fresh-body", START_FRESH_BODY).into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("start-fresh-cancel", CANCEL).safe(),
                            dialog_action("start-fresh-confirm", START_FRESH)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    session.update(cx, |s, cx| s.start_local_over(cx));
                                    Outcome::Close
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
    }
}

impl Render for Banner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::BANNER_VIEW, cx);
        let connection = match self.model.model().banner {
            Some(LinkBanner::Offline) => Connection::Offline,
            Some(LinkBanner::Reconnecting) => Connection::Reconnecting,
            Some(LinkBanner::CantConnect) => Connection::CantConnect,
            None => Connection::Online,
        };
        let lost = self.session.read(cx).local_lost();
        let session = self.session.clone();
        let connection = connection_banner("connection", connection)
            .focusable(&self.reconnect)
            .on_reconnect(move |_, _, cx| session.update(cx, |s, cx| s.retry_now(cx)));
        div()
            .id(names::BANNER)
            .track_focus(&self.root)
            .w_full()
            .flex()
            .flex_col()
            .child(connection)
            .when(lost, |column| {
                column.child(
                    banner("local-lost", Tone::Warning, LOCAL_LOST_MESSAGE).action(
                        button("start-fresh", START_FRESH)
                            .icon(Icon::Refresh)
                            .focusable(&self.start_fresh)
                            .on_click(cx.listener(|banner, _, window, cx| {
                                banner.ask_to_start_fresh(window, cx);
                            })),
                    ),
                )
            })
            .children(self.dialog.render())
    }
}
