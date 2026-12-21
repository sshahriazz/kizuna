//! Accessibility (slice 3.6; the sample's page; docs/04 §8.8.4, §11.1): setting rows with
//! switches, in two sections.
//!
//! - **Motion and emoji:** Reduce motion (on and fixed while the OS asks for it: it follows
//!   the OS, the owner's decision, re-read while the page is open); Animate emoji, coming soon
//!   (the preferences keep no field for it yet: contract-first).
//! - **Seeing and hearing** (v1's group): Announce new messages (synced; the message list says
//!   nothing while it is off); Underline links (synced: every link underlined at rest, not
//!   only links in running text, which always are); Always show focus rings (synced: rings
//!   after a click too). Both apply at once, everywhere, through the kit
//!   (`a11y::set_underline_links`, `a11y::set_focus_rings`; G127, owner decision D7).

use gpui::{Context, Entity, FocusHandle, Render, Subscription, Window};
use kizuna_client_view::settings::{AccessibilityArgs, AccessibilityModel, Page, words};
use kizuna_session::{Feed, Session, SessionEvent, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::prelude::*;

use super::body;
use crate::appearance::{Change, change};
use crate::names::ACCESSIBILITY_VIEW;

/// The accessibility page.
pub(crate) struct AccessibilityPage {
    feed: Feed<AccessibilityModel>,
    root: FocusHandle,
    reduce_motion: FocusHandle,
    announce: FocusHandle,
    underline: FocusHandle,
    rings: FocusHandle,
    _preferences: Subscription,
}

fn feed(page: &mut AccessibilityPage) -> &mut Feed<AccessibilityModel> {
    &mut page.feed
}

/// The OS's reduce motion, and this device's reduce motion, underline links and focus rings
/// now.
fn args(cx: &App) -> AccessibilityArgs {
    let prefs = a11y::prefs(cx);
    AccessibilityArgs {
        os_reduce_motion: prefs.os.reduce_motion,
        reduce_motion: prefs.reduce_motion,
        underline_links: prefs.underline_links,
        focus_rings: prefs.focus_rings,
    }
}

impl AccessibilityPage {
    pub(crate) fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let feed = Feed::new(&session, args(cx), feed, cx);
        // The synced preferences loaded (applied here first, by the sync): what shows follows.
        let preferences = cx.subscribe(&session, |page: &mut Self, _, event: &SessionEvent, cx| {
            if matches!(event, SessionEvent::Preferences) {
                page.follow(cx);
            }
        });
        Self {
            feed,
            root: cx.focus_handle(),
            reduce_motion: cx.focus_handle().tab_stop(true),
            announce: cx.focus_handle().tab_stop(true),
            underline: cx.focus_handle().tab_stop(true),
            rings: cx.focus_handle().tab_stop(true),
            _preferences: preferences,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let now = args(cx);
        self.feed.set_args(now, feed, cx);
    }

    fn set(&mut self, set: Change, cx: &mut Context<Self>) {
        change(set, cx);
        self.follow(cx);
    }
}

impl Render for AccessibilityPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(ACCESSIBILITY_VIEW, cx);
        // The OS's reduce motion, read again as windows redraw for it (the kit re-reads it as
        // a window becomes active, and GPUI redraws every window when it changes).
        self.follow(cx);
        let model = self.feed.model().clone();
        let me = cx.weak_entity();
        let reduce = switch("a11y-reduce-motion", words::REDUCE_MOTION)
            .label_shown(false)
            .toggle_state(model.reduce_motion)
            .disabled(model.reduce_motion_locked)
            .focusable(&self.reduce_motion)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| p.set(Change::ReduceMotion(on), cx));
            });
        // No field for it in the preferences yet: on (emoji play), and coming soon.
        let emoji = switch("a11y-animate-emoji", words::ANIMATE_EMOJI)
            .label_shown(false)
            .toggle_state(true)
            .disabled(true);
        let me = cx.weak_entity();
        let announce = switch("a11y-announce", words::ANNOUNCE)
            .label_shown(false)
            .toggle_state(model.announce)
            .focusable(&self.announce)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| p.set(Change::Announce(on), cx));
            });
        let me = cx.weak_entity();
        let underline = switch("a11y-underline", words::UNDERLINE_LINKS)
            .label_shown(false)
            .toggle_state(model.underline_links)
            .focusable(&self.underline)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| p.set(Change::UnderlineLinks(on), cx));
            });
        let me = cx.weak_entity();
        let rings = switch("a11y-focus-rings", words::FOCUS_RINGS)
            .label_shown(false)
            .toggle_state(model.focus_rings)
            .focusable(&self.rings)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |p, cx| p.set(Change::FocusRings(on), cx));
            });
        let motion = section("a11y-motion", words::MOTION_AND_EMOJI).child(
            panel()
                .rows()
                .child(
                    setting_row("a11y-reduce-motion-row", words::REDUCE_MOTION)
                        .about(model.reduce_motion_about)
                        .control(reduce),
                )
                .child(
                    setting_row("a11y-animate-emoji-row", words::ANIMATE_EMOJI)
                        .about(words::ANIMATE_EMOJI_SOON)
                        .control(emoji),
                ),
        );
        let readers = section("a11y-seeing", words::SEEING_AND_HEARING).child(
            panel()
                .rows()
                .child(
                    setting_row("a11y-announce-row", words::ANNOUNCE)
                        .about(words::ANNOUNCE_ABOUT)
                        .control(announce),
                )
                .child(
                    setting_row("a11y-underline-row", words::UNDERLINE_LINKS)
                        .about(words::UNDERLINE_LINKS_ABOUT)
                        .control(underline),
                )
                .child(
                    setting_row("a11y-focus-rings-row", words::FOCUS_RINGS)
                        .about(words::FOCUS_RINGS_ABOUT)
                        .control(rings),
                ),
        );
        div()
            .id("settings-accessibility")
            .track_focus(&self.root)
            .size_full()
            .child(body(Page::Accessibility).child(motion).child(readers))
    }
}
