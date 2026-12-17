//! A message row (docs/04 §9.6 "Message row"): the first of a run with its avatar and name
//! line, a continuation with its time on hover; then the reply quote, the body (or its
//! tombstone), the link cards, the reactions bar, the thread summary and, for yours, how it
//! stands. Drawn from the row as put together once ([`super::cache`]): its parts' ids are
//! plain names under the row's id.

use gpui::{App, ElementId, IntoElement, ParentElement as _, SharedString};
use kizuna_client_view::channel::{Content, SendState, words};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, avatar};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::message::{
    Lead, RowTint, SendNote, link_card, message_body, message_row, name_line, reply_quote,
    send_note, thread_line, tombstone,
};
use kizuna_ui_kit::virtual_list::Row;

use super::cache::PreparedMessage;
use super::{Act, Acts, reactions};
use crate::words::{PROFILES_LATER, THREADS_LATER};

/// The row's fill for its state.
fn tint(m: &PreparedMessage) -> RowTint {
    match m.row.state {
        SendState::Failed { .. } | SendState::Rejected { .. } => RowTint::Failed,
        SendState::Sending | SendState::Queued | SendState::Held => RowTint::Pending,
        SendState::Posted | SendState::Sent if m.row.mentions_you => RowTint::Mention,
        SendState::Posted | SendState::Sent => RowTint::Rest,
    }
}

/// The message `m`.
pub fn message(m: &PreparedMessage, acts: &Acts, cx: &mut App) -> Row {
    let row = &m.row;
    let lead = if row.first_in_group {
        Lead::Avatar(
            avatar("avatar", &m.author)
                .avatar_size(AvatarSize::Message)
                .decorative()
                .into_any_element(),
        )
    } else {
        Lead::Time(m.gutter.clone())
    };
    let mut el = message_row(m.id.clone(), lead).tint(tint(m));

    if row.first_in_group {
        let mut line = name_line("name", m.name.clone(), m.time.clone(), m.full_time.clone())
            .sent(row.state == SendState::Sent)
            .pinned(row.pinned)
            .profile_soon(PROFILES_LATER);
        if let Some((label, full)) = &m.edited {
            line = line.edited(label.clone(), full.clone());
        }
        el = el.child(line);
    }

    if let Some(reply) = &m.reply {
        let quote = reply_quote(
            "reply",
            reply.author.clone(),
            reply.text.clone(),
            reply.label.clone(),
        )
        .gone(reply.gone)
        .on_press(acts.press(Act::JumpTo(reply.to)));
        el = el.child(quote);
    }

    el = match (&row.content, &m.body) {
        (Content::Form(_), Some((blocks, jumbo))) => el.child(
            message_body("body", blocks.clone())
                .only_emoji(jumbo.clone())
                .own(row.author.you),
        ),
        (Content::Unreadable, _) => el.child(tombstone(Icon::InfoCircle, words::UNREADABLE)),
        _ => el.child(tombstone(Icon::Trash, words::DELETED)),
    };

    for (i, card) in m.cards.iter().enumerate() {
        el = el.child(
            link_card(
                ElementId::NamedInteger(SharedString::new_static("card"), i as u64),
                card.url.clone(),
                card.site.clone(),
            )
            .title(card.title.clone())
            .description(card.description.clone()),
        );
    }

    if let (Some(bar), Some(message)) = (&m.reactions, row.id) {
        el = el.child(reactions::bar(message, bar, acts));
    }

    if let Some(thread) = &m.thread {
        el = el.child(
            thread_line(
                "thread",
                thread.faces.clone(),
                thread.faces.len(),
                thread.count.clone(),
                thread.last.clone(),
                thread.label.clone(),
            )
            .reason(THREADS_LATER),
        );
    }

    if let Some(note) = &m.note {
        let kind = match row.state {
            SendState::Failed { .. } | SendState::Rejected { .. } => SendNote::Failed,
            SendState::Queued => SendNote::Queued,
            _ => SendNote::Pending,
        };
        let mut line = send_note("note", kind, note.clone());
        if let Some(local) = row.local {
            if matches!(row.state, SendState::Failed { .. }) {
                line = line.on_retry(acts.press(Act::Retry(local)));
            }
            if matches!(
                row.state,
                SendState::Failed { .. } | SendState::Rejected { .. }
            ) {
                line = line.on_delete(acts.press(Act::Discard(local)));
            }
        }
        el = el.child(line);
    }

    let space = if row.first_in_group {
        cx.theme().space.message_group
    } else {
        gpui::Pixels::ZERO
    };
    Row::new(m.label.clone(), el.into_any_element()).space_before(space)
}
