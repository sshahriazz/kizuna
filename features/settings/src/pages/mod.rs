//! The settings pages but Appearance (which names the identities, so it lives in
//! [`crate::appearance`]): each its own view, laid out as a settings page (docs/04 §5: at most
//! `layout-content-max` wide and centred, its title and intro, then its sections).

mod accessibility;
mod keybindings;
mod plain;
mod privacy;
mod privacy_dialogs;
mod profile;
mod profile_picture;
mod recorder;
mod security;
mod sessions;

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Task};
use kizuna_client_view::channel::Calendar;
use kizuna_client_view::settings::Page;
use kizuna_ui_kit::heading::page_title;
use kizuna_ui_kit::layout::{PageBody, page_body};
use kizuna_ui_kit::prelude::*;

pub(crate) use accessibility::AccessibilityPage;
pub(crate) use keybindings::KeybindingsPage;
pub(crate) use plain::PlainPage;
pub(crate) use privacy::PrivacyPage;
pub(crate) use profile::ProfilePage;
pub use profile::{OffsetIn, Zones};
pub(crate) use security::SecurityPage;
pub(crate) use sessions::SessionsPage;

use crate::clock::Clock;

/// `page`'s body: its title (the page's heading) and its intro, then what the caller adds.
pub(crate) fn body(page: Page) -> PageBody {
    page_body(("settings-body", page.index()))
        .child(page_title(("settings-title", page.index()), page.title()).intro(page.intro()))
}

/// The minute it is now (as Unix ms, the start of the minute) and the person's calendar.
pub(crate) fn now(cx: &App) -> (i64, Arc<Calendar>) {
    let clock = Clock::current(cx);
    let ms = clock.now_ms();
    (ms - ms.rem_euclid(60_000), Arc::clone(clock.calendar()))
}

/// Calls `tick` as each minute turns, while the view lives (so "2 minutes ago" moves on).
pub(crate) fn minutes<V: 'static>(
    cx: &mut Context<V>,
    tick: fn(&mut V, &mut Context<V>),
) -> Task<()> {
    cx.spawn(async move |view, cx| {
        loop {
            let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            if view.update(cx, tick).is_err() {
                break;
            }
        }
    })
}
