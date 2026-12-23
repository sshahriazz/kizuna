//! The Saved screen's rows and what they do: a row (where, who with their face, the words, when; a failed
//! send's why), its actions on hover, the same in its menu, and the intent each sends.

use gpui::{Context, FocusHandle, WeakEntity};
use kizuna_client_core::backend::SavedChange;
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::channels::words::{
    COMPLETED_EMPTY, DONT_SEND, IN_AN_HOUR, MARK_DONE, MARK_OPEN, NO_REMINDER, REMIND, REMOVE,
    RESCHEDULE, SAVED_HOW_SOON, SAVED_LOADING, SCHEDULE_HOW_SOON, SEND_NOW, SEND_NOW_SOON,
    TOMORROW,
};
use kizuna_client_view::channels::{Item, SavedRow, SavedTab};
use kizuna_client_view::people::times::tomorrow;
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::menu::{MenuEntry, item, separator};
use kizuna_ui_kit::prelude::*;

use crate::clock::Clock;
use crate::saved::SavedScreen;

/// The list's loading line.
pub(crate) const LOADING: &str = SAVED_LOADING;

const HOUR_MS: i64 = 3_600_000;

/// What a row's action does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Do {
    /// Saved: done, or back to Saved.
    Done(bool),
    /// Saved: a reminder in an hour, tomorrow at 09:00, or none.
    RemindInHour,
    RemindTomorrow,
    NoReminder,
    Remove,
    /// Scheduled: to an hour from now, or tomorrow at 09:00.
    RescheduleInHour,
    RescheduleTomorrow,
    DontSend,
}

/// The empty state's icon for `tab`.
pub(crate) const fn icon(tab: SavedTab) -> Icon {
    match tab {
        SavedTab::Saved => Icon::Bookmark,
        SavedTab::Completed => Icon::CircleCheck,
        SavedTab::Scheduled => Icon::Clock,
    }
}

/// How things get onto `tab`'s list (coming soon, said under an empty one).
pub(crate) const fn how(tab: SavedTab) -> &'static str {
    match tab {
        SavedTab::Saved => SAVED_HOW_SOON,
        SavedTab::Completed => COMPLETED_EMPTY,
        SavedTab::Scheduled => SCHEDULE_HOW_SOON,
    }
}

/// Tomorrow at 09:00 on the person's calendar.
fn tomorrow_nine(clock: &Clock) -> i64 {
    tomorrow(clock.calendar(), clock.now_ms()).saturating_add(9 * HOUR_MS)
}

/// The intent `what` sends for `item`, if it applies.
pub(crate) fn intent(item: Item, what: Do, clock: &Clock) -> Option<MessagingIntent> {
    let now_ms = clock.now_ms();
    match item {
        Item::Saved {
            channel,
            message,
            done,
            remind_at_ms,
        } => {
            let mut change = SavedChange {
                channel,
                message,
                saved: true,
                remind_at_ms,
                done,
            };
            match what {
                Do::Done(on) => change.done = on,
                Do::RemindInHour => change.remind_at_ms = Some(now_ms + HOUR_MS),
                Do::RemindTomorrow => change.remind_at_ms = Some(tomorrow_nine(clock)),
                Do::NoReminder => change.remind_at_ms = None,
                Do::Remove => change.saved = false,
                Do::RescheduleInHour | Do::RescheduleTomorrow | Do::DontSend => return None,
            }
            Some(MessagingIntent::SetSaved { change, now_ms })
        }
        Item::Scheduled { id, .. } => match what {
            Do::RescheduleInHour => Some(MessagingIntent::Reschedule {
                id,
                send_at_ms: now_ms + HOUR_MS,
                now_ms,
            }),
            Do::RescheduleTomorrow => Some(MessagingIntent::Reschedule {
                id,
                send_at_ms: tomorrow_nine(clock),
                now_ms,
            }),
            Do::DontSend => Some(MessagingIntent::CancelScheduled { id }),
            _ => None,
        },
    }
}

/// `row` as a line of the list box, `index` in it, with its roving `focus`; its main actions
/// on hover.
pub(crate) fn row(
    row: &SavedRow,
    index: usize,
    focus: &FocusHandle,
    cx: &mut Context<SavedScreen>,
) -> ListItem {
    let title = if row.author.is_empty() {
        row.place.clone()
    } else {
        format!("{} · {}", row.author, row.place)
    };
    let detail = match &row.problem {
        Some(why) => format!("{} — {why}", row.text),
        None => row.text.clone(),
    };
    let mut line = list_item(("saved-row", index), title)
        .kind(RowKind::Tall)
        .role(RowRole::Option)
        .detail(detail)
        .time(row.when.clone())
        .accessible_name(row.a11y_label.clone())
        .focusable(focus);
    if let Some(author) = row.author_id {
        let author = Person::new(&author.to_string(), row.author.clone());
        line = line.leading(
            avatar(("saved-face", index), &author)
                .avatar_size(AvatarSize::S20)
                .decorative(),
        );
    }
    let actions: &[(Do, Icon, &'static str)] = match row.item {
        Item::Saved { done: false, .. } => &[
            (Do::Done(true), Icon::CircleCheck, MARK_DONE),
            (Do::Remove, Icon::Trash, REMOVE),
        ],
        Item::Saved { done: true, .. } => &[
            (Do::Done(false), Icon::History, MARK_OPEN),
            (Do::Remove, Icon::Trash, REMOVE),
        ],
        Item::Scheduled { .. } => &[
            (Do::RescheduleTomorrow, Icon::Calendar, RESCHEDULE),
            (Do::DontSend, Icon::X, DONT_SEND),
        ],
    };
    // What the row is, not where: the list can move under the pointer.
    let it = row.item;
    for (n, (what, glyph, label)) in actions.iter().copied().enumerate() {
        line = line.action(
            icon_button(("saved-action", index * 4 + n), glyph, label)
                .on_click(cx.listener(move |s, _, _, cx| s.act(it, what, cx))),
        );
    }
    line
}

/// `row`'s menu: every action it has, on the row's item (not its place in the list, which
/// can change while the menu is open).
pub(crate) fn menu(row: &SavedRow, screen: WeakEntity<SavedScreen>) -> Vec<MenuEntry> {
    let it = row.item;
    let choose = |id: &'static str, label: &'static str, what: Do| {
        let screen = screen.clone();
        item(id, label)
            .on_choose(move |_, cx| {
                screen.update(cx, |s, cx| s.act(it, what, cx)).ok();
            })
            .entry()
    };
    match row.item {
        Item::Saved { done, .. } => vec![
            if done {
                choose("saved-menu-open", MARK_OPEN, Do::Done(false))
            } else {
                choose("saved-menu-done", MARK_DONE, Do::Done(true))
            },
            item("saved-menu-remind", REMIND)
                .icon(Icon::Bell)
                .submenu([
                    choose("saved-menu-hour", IN_AN_HOUR, Do::RemindInHour),
                    choose("saved-menu-tomorrow", TOMORROW, Do::RemindTomorrow),
                    choose("saved-menu-none", NO_REMINDER, Do::NoReminder),
                ])
                .entry(),
            separator(),
            choose("saved-menu-remove", REMOVE, Do::Remove),
        ],
        Item::Scheduled { .. } => vec![
            item("saved-menu-reschedule", RESCHEDULE)
                .icon(Icon::Calendar)
                .submenu([
                    choose("saved-menu-in-hour", IN_AN_HOUR, Do::RescheduleInHour),
                    choose("saved-menu-tomorrow-9", TOMORROW, Do::RescheduleTomorrow),
                ])
                .entry(),
            item("saved-menu-send-now", SEND_NOW)
                .disabled(true)
                .reason(SEND_NOW_SOON)
                .entry(),
            separator(),
            choose("saved-menu-dont-send", DONT_SEND, Do::DontSend),
        ],
    }
}
