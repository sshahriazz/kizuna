//! The panes' sizes, kept with the account's layout (docs/04 §5 "Saved"): read from the
//! engine's layout ([`Topic::Layout`]) and sent back as an `UpdateLayout` patch of what changed.
//!
//! A drag changes the width every frame, so nothing is sent while it lasts: the shell sends
//! once the pointer or the key comes up ([`Panes::save`] from its mouse-up and key-up). The
//! sample keeps no layout, so there the sizes live only in the window. A change the server
//! sends (another device) moves the panes unless one of ours is still unsent.

use gpui::{App, Entity, Pixels, px};
use kizuna_client_core::backend::layout::{PANEL_MAX, PANEL_MIN, SIDEBAR_MAX, SIDEBAR_MIN};
use kizuna_client_core::backend::{LayoutPatch, PanesPatch};
use kizuna_session::Session;
use kizuna_ui_kit::shell::PaneSizes;

/// The panes as the person left them, and whether a compact window's sidebar is open over the
/// main pane (never saved).
#[derive(Debug, Default)]
pub struct Panes {
    pub sizes: PaneSizes,
    pub peek: bool,
    /// What the account's layout says: what [`Self::save`] compares with.
    saved: PaneSizes,
}

impl Panes {
    /// The account's saved sizes.
    pub fn new(session: &Entity<Session>, cx: &App) -> Self {
        let saved = saved(session, cx);
        Self {
            sizes: saved,
            peek: false,
            saved,
        }
    }

    /// The account's layout changed: take it, unless a change of ours is still unsent (the
    /// engine applies ours at once, so ours is what it says then anyway). True if it moved.
    pub fn heard(&mut self, session: &Entity<Session>, cx: &App) -> bool {
        let layout = saved(session, cx);
        if layout == self.saved {
            return false;
        }
        let pending = self.sizes != self.saved;
        self.saved = layout;
        if pending || self.sizes == layout {
            return false;
        }
        self.sizes = layout;
        true
    }

    /// Sends what changed since the account's layout, if anything did (live only: the sample
    /// keeps no layout, and says so by changing nothing).
    pub fn save(&mut self, session: &Entity<Session>, cx: &mut App) {
        let Some(patch) = patch(self.saved, self.sizes) else {
            return;
        };
        self.saved = self.sizes;
        let patch = LayoutPatch::panes(patch);
        let refused = session.update(cx, |s, cx| s.update_layout(patch, cx)).err();
        if let Some(why) = refused {
            // Clamped to the contract's ranges first, so only a contract change gets here.
            log::warn!("the layout was refused: {why:?}");
        }
    }
}

/// The sizes in the account's layout.
fn saved(session: &Entity<Session>, cx: &App) -> PaneSizes {
    let layout = session.read(cx).layout().layout();
    let width = |w: Option<u32>| w.map(|w| px(w as f32));
    PaneSizes {
        sidebar: width(layout.sidebar_width),
        right: width(layout.right_panel_width),
        sidebar_collapsed: layout.sidebar_collapsed.unwrap_or(false),
        right_open: layout.right_panel_open.unwrap_or(false),
    }
}

/// A width in whole points, inside the contract's range.
fn points(width: Option<Pixels>, min: u32, max: u32) -> Option<u32> {
    let w = width?.as_f32();
    w.is_finite()
        .then(|| (w.round().max(0.0) as u32).clamp(min, max))
}

/// What changed from `before` to `now`, as the contract's patch; `None` if nothing did.
fn patch(before: PaneSizes, now: PaneSizes) -> Option<PanesPatch> {
    let sidebar = points(now.sidebar, SIDEBAR_MIN, SIDEBAR_MAX);
    let right = points(now.right, PANEL_MIN, PANEL_MAX);
    let changed = PanesPatch {
        sidebar_width: sidebar.filter(|_| now.sidebar != before.sidebar),
        right_panel_width: right.filter(|_| now.right != before.right),
        sidebar_collapsed: (now.sidebar_collapsed != before.sidebar_collapsed)
            .then_some(now.sidebar_collapsed),
        right_panel_open: (now.right_open != before.right_open).then_some(now.right_open),
    };
    (changed != PanesPatch::default()).then_some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_sent_inside_the_contracts_range() {
        let before = PaneSizes::default();
        assert_eq!(patch(before, before), None);
        let wider = PaneSizes {
            sidebar: Some(px(1000.0)),
            ..before
        };
        assert_eq!(
            patch(before, wider),
            Some(PanesPatch {
                sidebar_width: Some(SIDEBAR_MAX),
                ..PanesPatch::default()
            })
        );
        let open = PaneSizes {
            right_open: true,
            ..before
        };
        assert_eq!(
            patch(before, open),
            Some(PanesPatch {
                right_panel_open: Some(true),
                ..PanesPatch::default()
            })
        );
    }
}
