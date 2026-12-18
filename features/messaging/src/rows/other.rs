//! The rows that aren't someone's message: the top of the loaded run, day dividers, "New
//! messages" and system messages (docs/04 §9.6).

use gpui::{AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use kizuna_client_view::channel::SystemEvent;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::divider;
use kizuna_ui_kit::message::{Lead, message_row, system_line};
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::muted;

use super::cache::PreparedSystem;
use super::{Act, Acts};

/// The top: older messages loading, the older page failed (with Try again), or the channel's
/// start; in `small`, `text-muted`, where a message's text starts.
pub fn top(text: &SharedString, failed: bool, acts: &Acts, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let line = div().w_full().py(theme.space.day).px(theme.space.message_x);
    let el = if failed {
        let acts = acts.clone();
        line.child(
            inline_error("older-failed", text.clone())
                .on_retry(move |_, window, cx| acts.run(Act::RetryOlder, window, cx)),
        )
    } else {
        line.child(muted(text.clone()))
    };
    el.into_any_element()
}

/// A day divider (or, `strong`, the "New messages" one), `space-day` above and below, its rules
/// from where a message's text starts.
pub fn divider_row(text: &SharedString, strong: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let line = divider().label("divider", text.clone());
    let el = div()
        .w_full()
        .py(theme.space.day)
        .px(theme.space.message_x)
        .child(if strong { line.strong() } else { line });
    el.into_any_element()
}

/// A system message: its event's icon in the avatar column, then the sentence and the time;
/// a link in the sentence jumps to its message.
pub fn system(row: &PreparedSystem, acts: &Acts) -> impl IntoElement {
    let glyph = match row.event {
        SystemEvent::Joined => Icon::UserPlus,
        SystemEvent::Pinned { .. } => Icon::Pin,
    };
    let presses = row
        .links
        .iter()
        .map(|message| acts.press(Act::JumpTo(*message)))
        .collect();
    message_row(row.id.clone(), Lead::Icon(glyph)).child(system_line(
        "line",
        row.text.clone(),
        presses,
        row.time.clone(),
    ))
}
