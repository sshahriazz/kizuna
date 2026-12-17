//! The status bar (docs/04 §9.5 "Status bar"): `layout-statusbar` tall across the window's
//! foot, its items `space-4` apart, each an icon at `size-icon-sm` and words in `caption`,
//! `text-muted`. The connection as a status word (its dot in the state's tone), the round trip
//! while connected, `refresh` and "Synced" at rest or `loader` and "Syncing…" once something
//! has waited `delay-pending` for the server, and "Slow down" while the server limits sending.
//!
//! The only region that reads the round trip, so a connection update redraws it alone. It is a
//! `Status` region read out politely, named from the model's `a11y_label`: screen readers hear
//! the connection going and coming back, and "Slow down", but not the round trip or syncing,
//! which change too often to be read out.

use std::time::Instant;

use gpui::{Context, Entity};
use kizuna_client_view::StatusBarModel;
use kizuna_client_view::shell::status_bar as words;
use kizuna_session::{Feed, Moment, Session, rendered};
use kizuna_ui_kit::badge::status;
use kizuna_ui_kit::icon::{Icon, IconColor, IconSize, icon};
use kizuna_ui_kit::motion::Wake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::text::{caption, toned};

use super::{names, tone};

pub struct StatusBar {
    model: Feed<StatusBarModel>,
    /// When the current wait for the server began (the syncing item shows after
    /// `delay-pending`).
    syncing_since: Option<Instant>,
    tick: Wake,
}

fn model(bar: &mut StatusBar) -> &mut Feed<StatusBarModel> {
    &mut bar.model
}

fn retime(args: &mut Moment, now: Moment) {
    *args = now;
}

impl StatusBar {
    pub fn new(session: &Entity<Session>, cx: &mut Context<Self>) -> Self {
        let now = session.read(cx).now(cx);
        Self {
            model: Feed::new_timed(session, now, retime, model, cx),
            syncing_since: None,
            tick: Wake::new(),
        }
    }

    /// Whether "Syncing…" shows: something has waited for the server `delay-pending`.
    fn syncing(&mut self, window: &Window, cx: &App) -> bool {
        if !self.model.model().syncing {
            self.syncing_since = None;
            return false;
        }
        let now = cx.background_executor().now();
        let since = *self.syncing_since.get_or_insert(now);
        let at = since + cx.theme().motion.delay.pending;
        if now >= at {
            return true;
        }
        self.tick.at(at, window, cx);
        false
    }
}

/// A glyph and its words (`caption`, or in the warning tone), `space-1` apart; the glyph
/// turns while `waiting` (the loader).
fn item(
    id: &'static str,
    glyph: Icon,
    warning: bool,
    waiting: bool,
    words: SharedString,
    cx: &App,
) -> Stateful<Div> {
    let (color, shown) = if warning {
        (IconColor::Warning, toned(Tone::Warning, words.clone()))
    } else {
        (IconColor::Muted, caption(words.clone()))
    };
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(words)
        .flex()
        .items_center()
        .gap(cx.theme().space.s1)
        .child(
            icon(glyph)
                .icon_size(IconSize::Sm)
                .color(color)
                .waiting(waiting),
        )
        .child(shown)
}

impl Render for StatusBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::STATUS_BAR_VIEW, cx);
        let syncing = self.syncing(window, cx);
        let m = self.model.model();
        let theme = cx.theme();
        let (c, s, l) = (&theme.colors, &theme.space, &theme.layout);
        let link = status("status-link", tone(m.link.tone()), m.link_label.clone());
        let round_trip = m
            .round_trip
            .clone()
            .map(|rtt| item("status-rtt", Icon::Activity, false, false, rtt.into(), cx));
        let sync = if syncing {
            (Icon::Loader, words::SYNCING)
        } else {
            (Icon::Refresh, words::SYNCED)
        };
        let sync = item("status-sync", sync.0, false, syncing, sync.1.into(), cx);
        let slow = m.slow_down.then(|| {
            item(
                "status-slow-down",
                Icon::Hourglass,
                true,
                false,
                words::SLOW_DOWN.into(),
                cx,
            )
        });
        let bar = div()
            .id(names::STATUS_BAR)
            .debug_selector(|| names::STATUS_BAR.into())
            .role(Role::Status)
            .aria_label(SharedString::from(m.a11y_label.clone()))
            .flex_none()
            .w_full()
            .h(l.statusbar)
            .flex()
            .items_center()
            .gap(s.s4)
            .px(s.s3)
            .bg(c.bg_rail)
            .border_t(theme.line.divider)
            .border_color(c.border_subtle)
            .child(link)
            .children(round_trip)
            .child(sync)
            .children(slow);
        live(bar, Politeness::Polite)
    }
}
