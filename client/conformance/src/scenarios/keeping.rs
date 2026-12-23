//! Messaging's commands that keep messages for the person: saved messages
//! (and their reminders), and messages scheduled to send later. Both are
//! heard by the person's other sessions only.

use kizuna_client_core::backend::{
    ChannelId, ErrorCode, HistoryAnchor, MessageId, MessagingCommand, MessagingReply, Push,
    SavedChange, SavedItem, SavedPage, SavedQuery, SavedUpdate, ScheduledId, ScheduledMessage,
    ScheduledStatus,
};
use kizuna_contract_messaging::{self as messaging, saved, scheduled};

use super::{general_of_a_team, send, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "set_saved",
        covers: &[saved::SET_SAVED],
        run: set_saved,
    },
    Scenario {
        name: "fetch_saved",
        covers: &[saved::FETCH_SAVED],
        run: fetch_saved,
    },
    Scenario {
        name: "fetch_history_saved",
        covers: &[messaging::FETCH_HISTORY],
        run: fetch_history_saved,
    },
    Scenario {
        name: "schedule_message",
        covers: &[scheduled::SCHEDULE_MESSAGE],
        run: schedule_message,
    },
    Scenario {
        name: "reschedule_message",
        covers: &[scheduled::RESCHEDULE_MESSAGE],
        run: reschedule_message,
    },
    Scenario {
        name: "cancel_scheduled_message",
        covers: &[scheduled::CANCEL_SCHEDULED_MESSAGE],
        run: cancel_scheduled_message,
    },
    Scenario {
        name: "fetch_scheduled",
        covers: &[scheduled::FETCH_SCHEDULED],
        run: fetch_scheduled,
    },
];

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;

/// The person says `text` in `channel`: the message's id and when the
/// backend wrote it (its clock: the time later ones are asked against).
fn said(w: &mut dyn World, channel: ChannelId, text: &str) -> Result<(MessageId, i64), Failure> {
    let sent = w.me().messaging(send(channel, text))?;
    Ok(want!(
        sent,
        MessagingReply::MessageSent { id, created_at_ms, .. } => (id, created_at_ms)
    ))
}

fn save(channel: ChannelId, message: MessageId) -> SavedChange {
    SavedChange {
        channel,
        message,
        saved: true,
        remind_at_ms: None,
        done: false,
    }
}

fn set(w: &mut dyn World, change: SavedChange) -> Result<SavedUpdate, Failure> {
    let done = w.me().messaging(MessagingCommand::SetSaved(change))?;
    Ok(want!(done, MessagingReply::Saved(u) => u))
}

fn set_saved(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let (hi, now) = said(w, general, "hi")?;
    let kept = set(w, save(general, hi))?;
    same!(
        (
            kept.item.channel,
            kept.item.message,
            kept.item.remind_at_ms,
            kept.item.done_at_ms,
            kept.removed,
            kept.reminder
        ),
        (general, hi, None, None, false, false),
        "saved"
    );
    ensure!(kept.item.saved_at_ms > 0, "saved at a time: {kept:?}");
    let remind_at = now + HOUR_MS;
    let reminded = set(
        w,
        SavedChange {
            remind_at_ms: Some(remind_at),
            ..save(general, hi)
        },
    )?;
    same!(
        (reminded.item.remind_at_ms, reminded.item.reminded_at_ms),
        (Some(remind_at), None),
        "a reminder in an hour"
    );
    let done = set(
        w,
        SavedChange {
            done: true,
            ..save(general, hi)
        },
    )?;
    same!(
        (done.item.remind_at_ms, done.item.done_at_ms.is_some()),
        (None, true),
        "done, its reminder gone"
    );
    // Heard by the person's other sessions, not this one.
    w.me()
        .expect_quiet("saved_updated", |p| matches!(p, Push::SavedUpdated(_)))?;
    let unsave = SavedChange {
        saved: false,
        ..save(general, hi)
    };
    let gone = SavedUpdate {
        item: SavedItem {
            channel: general,
            message: hi,
            remind_at_ms: None,
            reminded_at_ms: None,
            done_at_ms: None,
            saved_at_ms: 0,
        },
        removed: true,
        reminder: false,
    };
    same!(set(w, unsave)?, gone, "unsaved");
    same!(set(w, unsave)?, gone, "unsaved again: the same");
    w.me().refused(
        MessagingCommand::SetSaved(SavedChange {
            remind_at_ms: Some(now - 1),
            ..save(general, hi)
        }),
        ErrorCode::Invalid,
        saved::BAD_REMIND_AT,
    )?;
    w.me().refused(
        MessagingCommand::SetSaved(save(general, unknown())),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        MessagingCommand::SetSaved(save(unknown(), hi)),
        ErrorCode::Forbidden,
        saved::CANNOT_SAVE,
    )
}

/// A page of history says which of its messages the person saved, done
/// ones too (G37), each once; a deleted one's isn't said.
fn fetch_history_saved(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let (open, _) = said(w, general, "open")?;
    let (done, _) = said(w, general, "done")?;
    let (plain, _) = said(w, general, "plain")?;
    let (gone, _) = said(w, general, "gone")?;
    for message in [open, done, gone] {
        set(w, save(general, message))?;
    }
    let finished = set(
        w,
        SavedChange {
            done: true,
            ..save(general, done)
        },
    )?;
    w.me().messaging(MessagingCommand::DeleteMessage {
        channel: general,
        message: gone,
    })?;
    let got = w.me().messaging(MessagingCommand::FetchHistory {
        channel: general,
        anchor: HistoryAnchor::Latest,
        limit: 10,
    })?;
    let page = want!(got, MessagingReply::History(h) => h);
    let mut marks: Vec<(MessageId, bool)> = page
        .saved
        .iter()
        .map(|s| (s.message, s.done_at_ms.is_some()))
        .collect();
    marks.sort();
    let mut want = vec![(open, false), (done, true)];
    want.sort();
    same!(
        marks,
        want,
        "the open and the done one, not {plain} nor {gone}"
    );
    let kept = page.saved.iter().find(|s| s.message == done);
    same!(kept, Some(&finished.item), "as the list has it");
    Ok(())
}

fn page(w: &mut dyn World, query: SavedQuery) -> Result<SavedPage, Failure> {
    let got = w.me().messaging(MessagingCommand::FetchSaved(query))?;
    Ok(want!(got, MessagingReply::SavedPage(p) => p))
}

/// A page's messages, and their words.
fn listed(page: &SavedPage) -> Vec<(MessageId, Option<String>)> {
    page.entries
        .iter()
        .map(|e| {
            let words = e.message.as_ref().and_then(|m| m.text()).map(str::to_owned);
            (e.item.message, words)
        })
        .collect()
}

fn open(limit: u32) -> SavedQuery {
    SavedQuery {
        done: false,
        before: None,
        limit,
    }
}

fn fetch_saved(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    same!(page(w, open(0))?, SavedPage::default(), "nothing saved yet");
    let (one, _) = said(w, general, "one")?;
    let (two, _) = said(w, general, "two")?;
    for message in [one, two] {
        set(w, save(general, message))?;
    }
    let all = page(w, open(0))?;
    same!(
        (listed(&all), all.more),
        (
            vec![(two, Some("two".into())), (one, Some("one".into()))],
            false
        ),
        "newest save first, with the message"
    );
    let first = page(w, open(1))?;
    same!(
        (listed(&first), first.more),
        (vec![(two, Some("two".into()))], true),
        "a page of one"
    );
    let last = first
        .entries
        .last()
        .map(|e| (e.item.saved_at_ms, e.item.message));
    let rest = page(
        w,
        SavedQuery {
            before: last,
            ..open(0)
        },
    )?;
    same!(
        (listed(&rest), rest.more),
        (vec![(one, Some("one".into()))], false),
        "the next page"
    );
    set(
        w,
        SavedChange {
            done: true,
            ..save(general, one)
        },
    )?;
    same!(
        listed(&page(w, open(0))?),
        [(two, Some("two".into()))],
        "open: not the done one"
    );
    let done = page(
        w,
        SavedQuery {
            done: true,
            ..open(0)
        },
    )?;
    same!(
        listed(&done),
        [(one, Some("one".into()))],
        "done: only the done one"
    );
    Ok(())
}

fn schedule(channel: ChannelId, text: &str, send_at_ms: i64) -> MessagingCommand {
    MessagingCommand::ScheduleMessage {
        channel,
        text: text.into(),
        formatted: None,
        send_at_ms,
    }
}

fn scheduled_now(answer: MessagingReply) -> Result<ScheduledMessage, Failure> {
    Ok(want!(answer, MessagingReply::Scheduled(s) => s))
}

/// #general of a new team, and the backend's time now.
fn general_now(w: &mut dyn World) -> Result<(ChannelId, i64), Failure> {
    let general = general_of_a_team(w)?;
    let (_, now) = said(w, general, "now")?;
    Ok((general, now))
}

fn schedule_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, now) = general_now(w)?;
    let at = now + DAY_MS;
    let kept = scheduled_now(w.me().messaging(schedule(general, "  tomorrow ", at))?)?;
    same!(
        (
            kept.channel,
            kept.text.as_deref(),
            kept.send_at_ms,
            kept.status,
            kept.message,
            kept.failure.as_str()
        ),
        (
            general,
            Some("tomorrow"),
            at,
            ScheduledStatus::Scheduled,
            None,
            ""
        ),
        "waiting, trimmed"
    );
    w.me().expect_quiet("scheduled_updated", |p| {
        matches!(p, Push::ScheduledUpdated(_))
    })?;
    w.me().refused(
        schedule(general, " ", at),
        ErrorCode::Invalid,
        messaging::EMPTY_BODY,
    )?;
    w.me().refused(
        schedule(general, "soon", now + 1_000),
        ErrorCode::Invalid,
        scheduled::BAD_SEND_AT,
    )?;
    w.me().refused(
        schedule(general, "never", now + 200 * DAY_MS),
        ErrorCode::Invalid,
        scheduled::BAD_SEND_AT,
    )?;
    w.me().refused(
        schedule(unknown(), "nowhere", at),
        ErrorCode::Forbidden,
        scheduled::CANNOT_SCHEDULE,
    )
}

fn reschedule(id: ScheduledId, send_at_ms: i64) -> MessagingCommand {
    MessagingCommand::RescheduleMessage { id, send_at_ms }
}

fn reschedule_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, now) = general_now(w)?;
    let kept = scheduled_now(w.me().messaging(schedule(general, "hi", now + DAY_MS))?)?;
    let later = now + 2 * DAY_MS;
    let moved = scheduled_now(w.me().messaging(reschedule(kept.id, later))?)?;
    same!(
        (
            moved.id,
            moved.send_at_ms,
            moved.status,
            moved.text.as_deref()
        ),
        (kept.id, later, ScheduledStatus::Scheduled, Some("hi")),
        "moved a day on"
    );
    w.me().refused(
        reschedule(kept.id, now),
        ErrorCode::Invalid,
        scheduled::BAD_SEND_AT,
    )?;
    w.me().refused(
        reschedule(unknown(), later),
        ErrorCode::NotFound,
        scheduled::NOT_SCHEDULED,
    )
}

fn cancel(id: ScheduledId) -> MessagingCommand {
    MessagingCommand::CancelScheduledMessage { id }
}

fn cancel_scheduled_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, now) = general_now(w)?;
    let kept = scheduled_now(w.me().messaging(schedule(general, "hi", now + DAY_MS))?)?;
    let ended = scheduled_now(w.me().messaging(cancel(kept.id))?)?;
    same!(
        (ended.id, ended.status, ended.text.as_deref()),
        (kept.id, ScheduledStatus::Cancelled, Some("hi")),
        "cancelled"
    );
    w.me().refused(
        cancel(kept.id),
        ErrorCode::NotFound,
        scheduled::NOT_SCHEDULED,
    )?;
    w.me().refused(
        reschedule(kept.id, now + 2 * DAY_MS),
        ErrorCode::NotFound,
        scheduled::NOT_SCHEDULED,
    )?;
    w.me().refused(
        cancel(unknown()),
        ErrorCode::NotFound,
        scheduled::NOT_SCHEDULED,
    )
}

fn waiting(w: &mut dyn World) -> Result<Vec<(Option<String>, i64)>, Failure> {
    let got = w.me().messaging(MessagingCommand::FetchScheduled)?;
    let got = want!(got, MessagingReply::ScheduledList(l) => l);
    Ok(got.into_iter().map(|s| (s.text, s.send_at_ms)).collect())
}

fn fetch_scheduled(w: &mut dyn World) -> Result<(), Failure> {
    same!(waiting(w)?, [], "nothing waiting");
    let (general, now) = general_now(w)?;
    let (first, second) = (now + DAY_MS, now + 2 * DAY_MS);
    w.me().messaging(schedule(general, "second", second))?;
    let soon = scheduled_now(w.me().messaging(schedule(general, "first", first))?)?;
    same!(
        waiting(w)?,
        [
            (Some("first".into()), first),
            (Some("second".into()), second)
        ],
        "soonest first"
    );
    w.me().messaging(cancel(soon.id))?;
    same!(
        waiting(w)?,
        [(Some("second".into()), second)],
        "a cancelled one isn't waiting"
    );
    Ok(())
}
