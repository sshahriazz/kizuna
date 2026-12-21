//! The window's one live region for what the session says (`Session::announce`, and the
//! engine's own announcements): "Joined Rust Tokyo.", "You're @ada.", a join that failed,
//! "Settings is now ⌘⇧Y.", "Searching…" (docs/04 §11.3 *Live regions*). It sits on the
//! window's root, so it is heard on every screen: onboarding, the main view, Settings.
//!
//! Each announcement is a node of its own, named by its words (politely, a status; urgent,
//! an alert read out at once), so the same words said twice are heard twice, and two said in
//! one update are both heard (the session keeps the last few, each with its serial). They are
//! taken away `delay-toast` after the last was said (a zero `delay-toast`, motion zeroed in
//! tests: they stay until the next). Its own small view: a new announcement redraws it alone,
//! never the screen under it.
//!
//! How the connection is (gone, back, "Slow down") is the status bar's to say on the main
//! view (its polite label); there it isn't said again. Elsewhere (the launch, onboarding),
//! where no status bar shows, it is said here.

use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Task, Window, div,
};
use kizuna_session::{Announcement, Session};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::press::{Politeness, spoken};

/// What the session said lately, while it is being heard.
pub struct Announcer {
    said: Vec<Announcement>,
    /// The serial heard last: one already said is never said again.
    heard: u64,
    /// The status bar shows (the main view): it says how the connection is.
    status_bar: bool,
    clear: Option<Task<()>>,
    _session: Subscription,
}

impl Announcer {
    pub fn new(session: &Entity<Session>, cx: &mut Context<Self>) -> Self {
        let heard = session.read(cx).announcement().map_or(0, |a| a.serial);
        let follow = cx.observe(session, |me: &mut Self, session, cx| {
            let heard = me.heard;
            let status_bar = me.status_bar;
            let new: Vec<Announcement> = session
                .read(cx)
                .announcements()
                .filter(|a| a.serial > heard)
                .cloned()
                .collect();
            let Some(last) = new.last() else {
                return;
            };
            me.heard = last.serial;
            let new: Vec<Announcement> = new
                .into_iter()
                .filter(|a| !(a.connection && status_bar))
                .collect();
            if new.is_empty() {
                return;
            }
            me.said = new;
            // A zero `delay-toast` (motion zeroed, in tests) means no timer, as for toasts.
            let stay = cx.theme().motion.delay.toast;
            me.clear = (!stay.is_zero()).then(|| {
                cx.spawn(async move |me, cx| {
                    cx.background_executor().timer(stay).await;
                    let _ = me.update(cx, |me, cx| {
                        me.said.clear();
                        cx.notify();
                    });
                })
            });
            cx.notify();
        });
        Self {
            said: Vec::new(),
            heard,
            status_bar: false,
            clear: None,
            _session: follow,
        }
    }

    /// Whether the status bar shows, saying how the connection is (the main view).
    pub fn set_status_bar(&mut self, shows: bool) {
        self.status_bar = shows;
    }

    /// What is being said now, oldest first (tests).
    #[must_use]
    pub fn saying(&self) -> &[Announcement] {
        &self.said
    }
}

impl Render for Announcer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.said.iter().map(|a| {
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
        }))
    }
}
