//! The connection banner (docs/04 §9.5 "Connection banner"), across the top of the main area
//! while the connection is down: "You're offline…" with Reconnect now, or "Reconnecting…". Its
//! own small view, so the connection's round trip (which it doesn't show) never redraws it.

use gpui::{Context, Entity, FocusHandle};
use kizuna_client_view::BannerModel;
use kizuna_client_view::shell::LinkBanner;
use kizuna_session::{Feed, Session, rendered};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{Connection, connection_banner};

use super::names;

pub struct Banner {
    session: Entity<Session>,
    model: Feed<BannerModel>,
    reconnect: FocusHandle,
}

fn model(banner: &mut Banner) -> &mut Feed<BannerModel> {
    &mut banner.model
}

impl Banner {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let model = Feed::new(&session, (), model, cx);
        Self {
            session,
            model,
            reconnect: cx.focus_handle().tab_stop(true),
        }
    }
}

impl Render for Banner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::BANNER_VIEW, cx);
        let connection = match self.model.model().banner {
            Some(LinkBanner::Offline) => Connection::Offline,
            Some(LinkBanner::Reconnecting) => Connection::Reconnecting,
            None => Connection::Online,
        };
        let session = self.session.clone();
        div().id(names::BANNER).w_full().child(
            connection_banner("connection", connection)
                .focusable(&self.reconnect)
                .on_reconnect(move |_, _, cx| session.update(cx, |s, cx| s.retry_now(cx))),
        )
    }
}
