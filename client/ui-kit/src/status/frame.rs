//! The screen-state frame (docs/04 §9.8 *Screen-state frame*): every screen draws the same
//! seven states, and the frame draws the one it is given. The kit takes the state as a value
//! and keeps no app-wide state; the screen gives it what each state shows.
//!
//! | State | Drawn |
//! |---|---|
//! | Loading | its skeleton (shaped like its content), after `delay-pending` |
//! | Empty | its empty state, centred |
//! | Populated | its content |
//! | Error | its screen error, centred |
//! | Offline | its content from the cache under the connection banner; actions that need the server are disabled with [`OFFLINE`] as their reason (the screen's, `Button::reason`) |
//! | Reconnecting | the same, with the banner's "Reconnecting…" |
//! | Permission denied | its permission-denied state, centred |
//!
//! Content replacing a skeleton fades in once per load (§7.3 row 20; instant under reduce
//! motion); a screen shown populated at first, or switching back to loaded content, shows it at
//! once. The connection banner stays drawn while online (it draws nothing then), so it can
//! grow in and shrink out (row 14).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Styled as _, Window, div,
};

use super::{Connection, SkeletonShape, child_id, connection_banner, skeleton};
use crate::ActiveTheme as _;
use crate::motion::Presence;
use crate::motion::choreography;

/// Why an action that needs the server is disabled while offline or reconnecting: give it to
/// the action's `reason` so its tooltip says it (§9.8).
pub const OFFLINE: &str = "You're offline";

/// A screen's state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ScreenState {
    #[default]
    Loading,
    Empty,
    Populated,
    Error,
    Offline,
    Reconnecting,
    PermissionDenied,
}

impl ScreenState {
    pub const ALL: [Self; 7] = [
        Self::Loading,
        Self::Empty,
        Self::Populated,
        Self::Error,
        Self::Offline,
        Self::Reconnecting,
        Self::PermissionDenied,
    ];

    /// Shows the screen's content (from the cache while offline or reconnecting).
    #[must_use]
    pub const fn shows_content(self) -> bool {
        matches!(self, Self::Populated | Self::Offline | Self::Reconnecting)
    }

    /// Actions that need the server can run: not while offline or reconnecting.
    #[must_use]
    pub const fn server_reachable(self) -> bool {
        !matches!(self, Self::Offline | Self::Reconnecting)
    }

    /// The connection banner's state.
    #[must_use]
    pub const fn connection(self) -> Connection {
        match self {
            Self::Offline => Connection::Offline,
            Self::Reconnecting => Connection::Reconnecting,
            _ => Connection::Online,
        }
    }
}

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A screen-state frame. Build it with [`screen_frame`]; its children are the content.
#[derive(IntoElement)]
pub struct ScreenFrame {
    id: ElementId,
    state: ScreenState,
    loading: Option<AnyElement>,
    empty: Option<AnyElement>,
    error: Option<AnyElement>,
    denied: Option<AnyElement>,
    content: Vec<AnyElement>,
    banner: bool,
    on_reconnect: Option<Handler>,
}

/// A frame drawing `state`, with element `id`. Give it what each state shows; its children
/// are the content (populated, and from the cache while offline).
#[must_use]
pub fn screen_frame(id: impl Into<ElementId>, state: ScreenState) -> ScreenFrame {
    ScreenFrame {
        id: id.into(),
        state,
        loading: None,
        empty: None,
        error: None,
        denied: None,
        content: Vec::new(),
        banner: true,
        on_reconnect: None,
    }
}

impl ScreenFrame {
    /// The skeleton shown while loading (three lines of text otherwise).
    #[must_use]
    pub fn loading(mut self, skeleton: impl IntoElement) -> Self {
        self.loading = Some(skeleton.into_any_element());
        self
    }

    /// The empty state.
    #[must_use]
    pub fn empty(mut self, empty: impl IntoElement) -> Self {
        self.empty = Some(empty.into_any_element());
        self
    }

    /// The screen error.
    #[must_use]
    pub fn error(mut self, error: impl IntoElement) -> Self {
        self.error = Some(error.into_any_element());
        self
    }

    /// The permission-denied state.
    #[must_use]
    pub fn denied(mut self, denied: impl IntoElement) -> Self {
        self.denied = Some(denied.into_any_element());
        self
    }

    /// Draws the connection banner itself (yes by default); no where the window's shell
    /// already draws it under the title bar.
    #[must_use]
    pub const fn banner(mut self, banner: bool) -> Self {
        self.banner = banner;
        self
    }

    /// What the connection banner's "Reconnect now" does.
    #[must_use]
    pub fn on_reconnect(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reconnect = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for ScreenFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

/// Kept beside the frame: the state it last drew, and the fade of content that replaced a
/// skeleton (none once it has nothing to fade).
struct Kept {
    last: ScreenState,
    fade: Option<Presence>,
}

impl RenderOnce for ScreenFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state;
        let kept = window.use_keyed_state(child_id(&self.id, "load"), cx, move |_, _| Kept {
            last: state,
            fade: None,
        });
        let content = state.shows_content();
        let fade = kept.update(cx, |kept, _| {
            if kept.last == ScreenState::Loading && content {
                kept.fade = Some(Presence::new());
            } else if !content {
                kept.fade = None;
            }
            kept.last = state;
            kept.fade.clone()
        });
        let theme = Arc::clone(cx.theme());
        let opacity = fade.map_or(1.0, |fade| {
            let policy = choreography::first_load(&theme.motion).presence;
            fade.sample(true, &policy, window, cx).opacity()
        });
        let centred = |el: Option<AnyElement>| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .children(el)
                .into_any_element()
        };
        let body = match state {
            ScreenState::Loading => self.loading.unwrap_or_else(|| {
                skeleton(
                    child_id(&self.id, "skeleton"),
                    "Loading",
                    SkeletonShape::Lines(3),
                )
                .into_any_element()
            }),
            ScreenState::Empty => centred(self.empty),
            ScreenState::Error => centred(self.error),
            ScreenState::PermissionDenied => centred(self.denied),
            ScreenState::Populated | ScreenState::Offline | ScreenState::Reconnecting => div()
                .size_full()
                .opacity(opacity)
                .children(self.content)
                .into_any_element(),
        };
        let banner = self.banner.then(|| {
            let banner = connection_banner(child_id(&self.id, "connection"), state.connection());
            match self.on_reconnect {
                Some(handler) => banner.on_reconnect(move |e, window, cx| handler(e, window, cx)),
                None => banner,
            }
        });
        div()
            .id(self.id)
            .size_full()
            .flex()
            .flex_col()
            .children(banner)
            .child(div().flex_1().min_h_0().w_full().child(body))
    }
}
