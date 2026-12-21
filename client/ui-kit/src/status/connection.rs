//! The connection banner (docs/04 §9.5 *Connection banner*, §9.8 *Banner*, §7.3 row 14): a
//! banner right under the title bar, in warning colours, one line and `size-control` tall
//! (within the 40 px the shell gives it). Offline: `wifi-off`, "You're offline. Messages will
//! send when you're back." and a Small soft "Reconnect now" with `refresh`. Reconnecting: the
//! turning `loader` and "Reconnecting…". Can't connect (it failed again and again and stopped
//! trying, owner D13): the danger colours, `alert-circle`, "Can't connect to the server.
//! Messages will send once it's back." and a Small soft "Retry" with `refresh`. It pushes the content below it down, never covering
//! it; it grows in and shrinks out on [`BannerMotion`]. A polite live region (§11.3), "Can't
//! connect" too: a status in danger colours, never an alert.
//!
//! Keep it drawn while online too ([`Connection::Online`] draws nothing): its motion state
//! lives beside it, so a banner drawn only while offline could never animate.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Styled as _, Window, div,
};

use super::banner::{Bar, bar};
use super::{BannerMotion, child_id, kept_focus};
use crate::ActiveTheme as _;
use crate::button::button;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::theme::Tone;
use crate::traits::Clickable as _;

/// What the app knows about its connection to the server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Connection {
    /// Connected: no banner.
    #[default]
    Online,
    /// The connection is lost; messages wait to send.
    Offline,
    /// Trying to connect again.
    Reconnecting,
    /// It failed again and again and stopped trying: Retry.
    CantConnect,
}

/// The offline banner's message (§12's voice: what happened, and what it means for you).
pub const OFFLINE_MESSAGE: &str = "You're offline. Messages will send when you're back.";

/// The reconnecting banner's message.
pub const RECONNECTING: &str = "Reconnecting…";

/// The can't-connect banner's message (§12: what happened, and what it means for you).
pub const CANT_CONNECT_MESSAGE: &str =
    "Can't connect to the server. Messages will send once it's back.";

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The connection banner. Build it with [`connection_banner`].
#[derive(IntoElement)]
pub struct ConnectionBanner {
    id: ElementId,
    connection: Connection,
    on_reconnect: Option<Handler>,
    focus: Option<FocusHandle>,
}

/// The connection banner for `connection`, with element `id`.
#[must_use]
pub fn connection_banner(id: impl Into<ElementId>, connection: Connection) -> ConnectionBanner {
    ConnectionBanner {
        id: id.into(),
        connection,
        on_reconnect: None,
        focus: None,
    }
}

impl ConnectionBanner {
    /// What "Reconnect now" (offline) and "Retry" (can't connect) do; without it, the banner
    /// has no action.
    #[must_use]
    pub fn on_reconnect(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reconnect = Some(Rc::new(handler));
        self
    }

    /// "Reconnect now"'s Tab stop (the banner keeps one of its own otherwise).
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

/// Kept beside the banner across frames: its motion, and what it last showed (drawn while it
/// goes, after the connection is back).
struct Kept {
    motion: BannerMotion,
    shown: Rc<Cell<Connection>>,
}

impl RenderOnce for ConnectionBanner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kept = window.use_keyed_state(child_id(&self.id, "motion"), cx, |_, _| Kept {
            motion: BannerMotion::new(),
            shown: Rc::new(Cell::new(Connection::Online)),
        });
        let (motion, shown) = {
            let kept = kept.read(cx);
            (kept.motion.clone(), Rc::clone(&kept.shown))
        };
        let present = self.connection != Connection::Online;
        if present {
            shown.set(self.connection);
        }
        let theme = Arc::clone(cx.theme());
        let height = theme.size.control + theme.line.divider;
        let selector = self.id.to_string();
        let slot = div()
            .id(self.id.clone())
            .debug_selector(move || selector)
            .w_full()
            .flex_none()
            .overflow_hidden();
        let Some(frame) = motion.frame(present, height, window, cx) else {
            return slot;
        };
        let (glyph, message, tone) = match shown.get() {
            Connection::Reconnecting => (
                icon(Icon::Loader)
                    .icon_size(IconSize::Md)
                    .color(IconColor::Warning)
                    .waiting(true),
                RECONNECTING,
                Tone::Warning,
            ),
            Connection::CantConnect => (
                icon(Icon::AlertCircle)
                    .icon_size(IconSize::Md)
                    .color(IconColor::Danger),
                CANT_CONNECT_MESSAGE,
                Tone::Danger,
            ),
            Connection::Offline | Connection::Online => (
                icon(Icon::WifiOff)
                    .icon_size(IconSize::Md)
                    .color(IconColor::Warning),
                OFFLINE_MESSAGE,
                Tone::Warning,
            ),
        };
        let label = match shown.get() {
            Connection::Offline => Some("Reconnect now"),
            Connection::CantConnect => Some("Retry"),
            Connection::Online | Connection::Reconnecting => None,
        };
        let action = match (label, self.on_reconnect) {
            (Some(label), Some(handler)) => {
                let focus = self
                    .focus
                    .unwrap_or_else(|| kept_focus(&self.id, "reconnect-focus", window, cx));
                let action = button(child_id(&self.id, "reconnect"), label)
                    .icon(Icon::Refresh)
                    .focusable(&focus);
                // A going banner's action does nothing.
                Some(if frame.interactive {
                    action.on_click(move |event, window, cx| handler(event, window, cx))
                } else {
                    action
                })
            }
            _ => None,
        };
        let bar = bar(
            Bar {
                id: child_id(&self.id, "bar"),
                tone,
                glyph: glyph.into_any_element(),
                message: message.into(),
                action,
                rule_above: false,
                one_line: true,
                content: frame.text,
                polite: true,
            },
            window,
            cx,
        )
        .h(height);
        slot.h(height * frame.open)
            .opacity(frame.opacity)
            .child(bar)
    }
}
