//! A message row (docs/04 §9.6 "Message row"): the first of a run with its avatar and name
//! line, a continuation with its time on hover; then the reply quote, the body (or its
//! tombstone), the link cards, the reactions bar, the thread summary and, for yours, how it
//! stands. Drawn from the row as put together once ([`super::cache`]): its parts' ids are
//! plain names under the row's id. Its motion this frame comes from the row's
//! [`RowMotion`]: the fills, the note's fade, the sent check, the chips and the jumbo emoji.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, Styled as _,
};
use gpui::{Window, div};
use kizuna_client_view::channel::{Content, SendState, words};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, avatar};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::message::{
    Lead, MessageRow, RowTint, SendNote, link_card, message_body, message_marks, message_row,
    name_line, reply_quote, send_note, thread_line, tombstone,
};

use super::cache::PreparedMessage;
use super::motion::{Fills, RowMotion};
use super::{Act, Acts, reactions, toolbar};
use crate::names::{JUMPED_ROW, SEND_NOTE};

/// The row's fill at rest: a mention of you, or the surface.
fn resting(m: &PreparedMessage) -> RowTint {
    if m.row.mentions_you {
        RowTint::Mention
    } else {
        RowTint::Rest
    }
}

/// How a row is filled this frame: its tint, blended from another by an amount, and its
/// sent edge's strength (where the identity has one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RowFill {
    pub tint: RowTint,
    pub blend: Option<(RowTint, f32)>,
    pub edge: Option<f32>,
}

/// The fill of a message at rest as `rest`, in `state`, yours or not, as it stands with its
/// motion this frame (`fills`; none: as it is, still). Where the identity has a sent edge
/// (`edged`), your messages carry it in place of the fresh tint.
pub(super) fn look(
    rest: RowTint,
    state: &SendState,
    yours: bool,
    fills: Option<Fills>,
    edged: bool,
) -> RowFill {
    let failed = matches!(state, SendState::Failed { .. } | SendState::Rejected { .. });
    let pending = matches!(
        state,
        SendState::Sending | SendState::Queued | SendState::Held
    );
    let edge = |strength: f32| (edged && yours).then_some(strength);
    let Some(f) = fills else {
        let tint = if failed {
            RowTint::Failed
        } else if pending && !edged {
            RowTint::Pending
        } else {
            rest
        };
        let edge = edge(if pending { 1.0 } else { 0.0 });
        return RowFill {
            tint,
            blend: None,
            edge,
        };
    };
    // The fresh tint (or, yours where the identity has the edge, the edge).
    let fresh = if edged && yours { 0.0 } else { f.fresh };
    let (tint, blend) = if failed || f.failed > 0.0 {
        // Turning to the failed fill (row 28), or back from it (row 29).
        let from = if fresh > 0.0 { RowTint::Pending } else { rest };
        (RowTint::Failed, Some((from, f.failed)))
    } else if f.jump > 0.0 {
        (rest, Some((RowTint::Highlight, 1.0 - f.jump)))
    } else if fresh > 0.0 {
        (rest, Some((RowTint::Pending, 1.0 - fresh)))
    } else {
        (rest, None)
    };
    RowFill {
        tint,
        blend,
        edge: edge(f.fresh),
    }
}

/// `el` filled as [`look`] says for `m`.
fn fill(m: &PreparedMessage, fills: Option<Fills>, edged: bool, el: MessageRow) -> MessageRow {
    let look = look(resting(m), &m.row.state, m.row.author.you, fills, edged);
    let el = el.tint(look.tint);
    let el = match look.blend {
        Some((from, amount)) => el.blend(from, amount),
        None => el,
    };
    match look.edge {
        Some(strength) => el.sent_edge(strength),
        None => el,
    }
}

/// The message `m`, with its `motion` this frame (none: drawn still).
pub fn message(
    m: &PreparedMessage,
    acts: &Acts,
    motion: Option<&RowMotion>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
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
    let edged = cx.theme().line.sent > gpui::Pixels::ZERO;
    let fills = motion.map(|motion| motion.fills(window, cx));
    let mut el = fill(m, fills, edged, message_row(m.id.clone(), lead));

    if row.first_in_group {
        let mut line = name_line("name", m.name.clone(), m.time.clone(), m.full_time.clone())
            .sent(row.state == SendState::Sent)
            .when_some(motion, |line, motion| line.sent_check(motion.check()))
            .pinned(row.pinned)
            .saved(row.saved)
            .on_profile(acts.profile(row.author.id));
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
                .when_some(motion, |body, motion| body.playing(motion.jumbo().to_vec()))
                .own(row.author.you),
        ),
        (Content::Unreadable, _) => el.child(tombstone(Icon::InfoCircle, words::UNREADABLE)),
        _ => el.child(tombstone(Icon::Trash, words::DELETED)),
    };

    if !row.first_in_group {
        // A continuation has no name line: its marks sit under its body (docs/04 §9.6).
        let marks = message_marks("marks", row.pinned, row.saved, m.edited.clone());
        if !marks.is_empty() {
            el = el.child(marks);
        }
    }

    // attachments (batch 1b)
    if let Some(files) = super::attachments(m, acts, window, cx) {
        el = el.child(files);
    }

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

    if let Some(message) = row.id {
        let (timing, now, reduce) = (
            cx.theme().motion,
            cx.background_executor().now(),
            cx.reduce_motion(),
        );
        let chips = motion.map(|motion| motion.chips(&timing, now, reduce));
        let chips = chips.as_deref().map(Vec::as_slice);
        if let Some(bar) = reactions::bar(message, row.key, m.reactions.as_ref(), chips, acts) {
            el = el.child(bar);
        }
    }

    if let (Some(thread), Some(message)) = (&m.thread, row.id) {
        el = el.child(
            thread_line(
                "thread",
                thread.faces.clone(),
                thread.faces.len(),
                thread.count.clone(),
                thread.last.clone(),
                thread.label.clone(),
            )
            .on_press(acts.press(Act::OpenThread {
                thread: thread.channel,
                root: message,
            })),
        );
    }

    let note_shown = m.note.as_ref().and_then(|_| match motion {
        Some(motion) => motion.note(row.state == SendState::Sending, window, cx),
        None => Some(1.0),
    });
    if let (Some(note), Some(opacity)) = (&m.note, note_shown) {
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
        let note = div()
            .debug_selector(|| SEND_NOTE.into())
            .when(opacity < 1.0, |d| d.opacity(opacity));
        el = el.child(note.child(line));
    }
    // The hover toolbar over the plate's top edge, outside the row (a tinted row clips), and
    // right-click for the actions menu.
    let toolbar = toolbar::toolbar_for(m, acts, cx);
    let menu = right_click(m, acts);
    let el = div()
        .relative()
        .child(el)
        .children(toolbar)
        .when_some(menu, |d, menu| {
            d.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                menu(event.position, window, cx);
            })
        });
    if fills.is_some_and(|f| f.jump > 0.0) {
        // Jumped to (tests find it while its tint shows).
        return div()
            .debug_selector(|| JUMPED_ROW.into())
            .child(el)
            .into_any_element();
    }
    el.into_any_element()
}

/// What right-clicking message `m` does: its actions menu, or the menu of yours that failed to
/// send; none for a row with neither.
fn right_click(
    m: &PreparedMessage,
    acts: &Acts,
) -> Option<impl Fn(gpui::Point<gpui::Pixels>, &mut Window, &mut App) + 'static> {
    let row = &m.row;
    let failed = match row.state {
        SendState::Failed { .. } => Some(true),
        SendState::Rejected { .. } => Some(false),
        _ => None,
    };
    let act: Box<dyn Fn(gpui::Point<gpui::Pixels>) -> Act> = match (row.id, row.local, failed) {
        (Some(message), _, _) if row.actions => Box::new(move |at| Act::More(message, at)),
        (None, Some(local), Some(retry)) => Box::new(move |at| Act::Failed(local, retry, at)),
        _ => return None,
    };
    let acts = acts.clone();
    Some(move |at, window: &mut Window, cx: &mut App| acts.run(act(at), window, cx))
}
