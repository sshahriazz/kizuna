//! The window's one live region for what the session says (`Session::announce`, and the
//! engine's own announcements): "Joined Rust Tokyo.", "You're @ada.", a join that failed,
//! "Settings is now ⌘⇧Y.", "Searching…" (docs/04 §11.3 *Live regions*). It sits on the
//! window's root, so it is heard on every screen: onboarding, the main view, Settings.
//!
//! Each announcement is a node of its own, named by its words (politely, a status; urgent,
//! an alert read out at once), so the same words said twice are heard twice. It is taken away
//! `delay-toast` after it was said, unless another came meanwhile (a zero `delay-toast`, motion
//! zeroed in tests: it stays until the next). Its own small view: a new
//! announcement redraws it alone, never the screen under it.

use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Task, Window, div,
};
use kizuna_session::{Announcement, Session};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::press::{Politeness, spoken};

/// What the session last said, while it is being heard.
pub struct Announcer {
    said: Option<Announcement>,
    /// The serial heard last: one already said is never said again.
    heard: u64,
    clear: Option<Task<()>>,
    _session: Subscription,
}

impl Announcer {
    pub fn new(session: &Entity<Session>, cx: &mut Context<Self>) -> Self {
        let heard = session.read(cx).announcement().map_or(0, |a| a.serial);
        let follow = cx.observe(session, |me: &mut Self, session, cx| {
            let Some(new) = session
                .read(cx)
                .announcement()
                .filter(|a| a.serial != me.heard)
                .cloned()
            else {
                return;
            };
            me.heard = new.serial;
            me.said = Some(new);
            // A zero `delay-toast` (motion zeroed, in tests) means no timer, as for toasts.
            let stay = cx.theme().motion.delay.toast;
            me.clear = (!stay.is_zero()).then(|| {
                cx.spawn(async move |me, cx| {
                    cx.background_executor().timer(stay).await;
                    let _ = me.update(cx, |me, cx| {
                        me.said = None;
                        cx.notify();
                    });
                })
            });
            cx.notify();
        });
        Self {
            said: None,
            heard,
            clear: None,
            _session: follow,
        }
    }

    /// What is being said now (tests).
    #[must_use]
    pub fn saying(&self) -> Option<&Announcement> {
        self.said.as_ref()
    }
}

impl Render for Announcer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let region = self.said.as_ref().map(|a| {
            let politeness = if a.urgent {
                Politeness::Assertive
            } else {
                Politeness::Polite
            };
            // An id only needs to change with each announcement.
            let id = (
                "announcement",
                usize::try_from(a.serial).unwrap_or_default(),
            );
            spoken(id, a.text.clone(), politeness)
        });
        div().children(region)
    }
}
