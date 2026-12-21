//! The connection banner (docs/04 §9.5 "Connection banner"), across the top of the main area
//! while the connection is down: "You're offline…" with Reconnect now, "Reconnecting…", or
//! "Can't connect to the server…" with Retry (owner D13). Under it, while this device's saved
//! copy can't be opened (its key gone from the keychain, G84), a warning banner with Start fresh:
//! the copy is never wiped unless the person chooses it. Its own small view, so the connection's
//! round trip (which it doesn't show) never redraws it.

use gpui::{Context, Entity, FocusHandle, Subscription};
use kizuna_client_view::BannerModel;
use kizuna_client_view::shell::LinkBanner;
use kizuna_session::{Feed, Session, SessionEvent, rendered};
use kizuna_ui_kit::button::button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{Connection, banner, connection_banner};

use super::names;

/// What the banner says while the saved copy can't be opened (docs/04 §9.5).
pub const LOCAL_LOST_MESSAGE: &str = "Kizuna can't open what it saved on this device: its key is \
     missing from the keychain. Until you start fresh, new messages are kept only while Kizuna is \
     open.";

/// Its action: wipes the copy that can't be opened and starts a new one.
pub const START_FRESH: &str = "Start fresh";

pub struct Banner {
    session: Entity<Session>,
    model: Feed<BannerModel>,
    reconnect: FocusHandle,
    start_fresh: FocusHandle,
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
        Self {
            session,
            model,
            reconnect: cx.focus_handle().tab_stop(true),
            start_fresh: cx.focus_handle().tab_stop(true),
            _local: local,
        }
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
        let session = self.session.clone();
        div()
            .id(names::BANNER)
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
                            .on_click(move |_, _, cx| {
                                session.update(cx, |s, cx| s.start_local_over(cx));
                            }),
                    ),
                )
            })
    }
}
