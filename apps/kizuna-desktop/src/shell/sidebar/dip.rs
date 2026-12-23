//! The Inbox shortcut's dip (docs/04 §8.6 `inbox`, G155): a new mention of the person or a reply
//! to them lands in the tray. `kizuna_client_view::inbox::arrival` says which ones do (mutes, do
//! not disturb); here is what the window knows: it is in front, and the shortcut is on screen
//! (the tree isn't scrolled past it). The icon is a leaf view of its own, so the moment redraws
//! it alone, and it keeps to once per `icon-quiet` itself.

use gpui::{AnyWindowHandle, AppContext as _, Context, Entity, Window};
use kizuna_client_view::inbox::arrival;
use kizuna_feature_inbox::Clock;
use kizuna_ui_kit::icon::{Icon, IconMoment};
use kizuna_ui_kit::motion::MomentPlayer;

use super::Sidebar;

/// The tray, and how many notifications had arrived when it was last looked at.
pub(super) struct Dip {
    pub(super) tray: Entity<IconMoment>,
    window: AnyWindowHandle,
    arrivals: u64,
}

impl Dip {
    pub(super) fn new(window: &Window, cx: &mut Context<Sidebar>) -> Self {
        Self {
            tray: cx.new(|_| IconMoment::new(Icon::Inbox, MomentPlayer::new())),
            window: window.window_handle(),
            arrivals: 0,
        }
    }
}

impl Sidebar {
    /// The inbox moved: a notification that has just come dips the tray.
    pub(super) fn arrived_in_inbox(&mut self, cx: &mut Context<Self>) {
        let dips = {
            let engine = self.session.read(cx).engine();
            let store = engine.notifications();
            let (arrivals, last) = store.arrivals();
            let before = std::mem::replace(&mut self.dip.arrivals, arrivals);
            let clock = Clock::current(cx);
            let local = store.prefs().schedule.as_ref();
            let local = local.and_then(|s| clock.local_in(&s.timezone));
            arrivals > before
                && last.is_some_and(|new| arrival::dips(engine, new, clock.now_ms(), local))
        };
        let seen = cx.active_window() == Some(self.dip.window)
            && self.list.logical_scroll_top().item_ix == 0;
        if dips && seen {
            self.dip.tray.update(cx, |tray, cx| tray.landed(cx));
        }
    }

    /// The tray's icon (tests).
    #[must_use]
    pub const fn tray(&self) -> &Entity<IconMoment> {
        &self.dip.tray
    }
}
