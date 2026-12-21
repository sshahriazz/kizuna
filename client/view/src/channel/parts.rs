//! The parts of a message row (docs/04 §9.6): its words read out, the
//! reply quote, the reactions bar, the thread line and a system message's
//! sentence, each with what screen readers hear for it.

use kizuna_client_core::backend::{ChatMessage, MessageId, MessageKind, ReactionCount};

use super::context::Context;
use super::{
    AddReaction, MentionName, Reaction, Reactions, ReplyQuote, SystemEvent, SystemPart, ThreadLine,
    words,
};
use crate::body::{Block, BodyForm, Span};

/// The words of `form` on one line, as screen readers hear them and a
/// quote shows them: mentions by name, a spoiler hidden ("(spoiler)"), at
/// most `max` characters.
pub(super) fn line_of(form: &BodyForm, cx: &Context<'_>, max: usize) -> String {
    let mut out = String::new();
    for block in form.blocks() {
        if let Block::Code { text, .. } = block {
            gap(&mut out);
            out.push_str(text);
            continue;
        }
        for line in block.lines() {
            gap(&mut out);
            let mut hidden = false;
            for span in line {
                match span {
                    Span::Text { marks, .. } if marks.spoiler => {
                        // One "(spoiler)" for a run of hidden pieces.
                        if !hidden {
                            out.push_str(words::SPOILER);
                        }
                        hidden = true;
                    }
                    Span::Text { text, .. } => {
                        hidden = false;
                        out.push_str(text);
                    }
                    Span::Mention(mention) => {
                        hidden = false;
                        out.push_str(&cx.mention(*mention).words);
                    }
                }
            }
        }
    }
    words::one_line(&out, max)
}

/// A space before the next line's words (none at the start).
fn gap(out: &mut String) {
    if !out.is_empty() {
        out.push(' ');
    }
}

/// The words of `mentions` in `form`, each once, in the order they come.
pub(super) fn mentions_in(form: &BodyForm, cx: &Context<'_>) -> Vec<MentionName> {
    let mut out: Vec<MentionName> = Vec::new();
    for mention in form.mentions() {
        if !out.iter().any(|m| m.mention == *mention) {
            out.push(cx.mention(*mention));
        }
    }
    out
}

/// A message's words as a line elsewhere says them (a reply's quote, the
/// label): its text, or what stands for it.
fn excerpt(m: &ChatMessage, cx: &Context<'_>, max: usize) -> String {
    match &m.kind {
        MessageKind::Text(body) => line_of(body.form(), cx, max),
        MessageKind::Deleted => words::ORIGINAL_DELETED.to_owned(),
        MessageKind::Unreadable => words::UNREADABLE.to_owned(),
        MessageKind::Joined | MessageKind::Pinned { .. } => sentence(&system(m, cx).1),
    }
}

/// The line above a reply (§9.6 "Reply quote").
pub(super) fn reply_quote(to: MessageId, cx: &Context<'_>) -> ReplyQuote {
    let original = cx.original(to);
    let gone = original.is_some_and(|o| matches!(o.kind, MessageKind::Deleted));
    let author = original
        .filter(|_| !gone)
        .map(|o| cx.people.name(o.author_id));
    let text = match original {
        Some(o) => excerpt(o, cx, words::EXCERPT_MAX),
        None => words::ORIGINAL_MISSING.to_owned(),
    };
    let a11y_label = words::replying(author.as_deref(), &text);
    ReplyQuote {
        to,
        author,
        text,
        gone,
        a11y_label,
    }
}

/// The reactions bar of `reactions` (none: no bar). §8.8.5: at most
/// [`kizuna_client_core::backend::messaging::limits::REACTIONS_MAX`]
/// different emoji; where you can't react there is no add chip and only
/// your own chips toggle.
pub(super) fn reactions(reactions: &[ReactionCount], cx: &Context<'_>) -> Option<Reactions> {
    if reactions.is_empty() {
        return None;
    }
    let chips: Vec<Reaction> = reactions
        .iter()
        .map(|r| Reaction {
            emoji: r.emoji.clone(),
            count: r.count,
            mine: r.me,
            toggles: cx.may_react || r.me,
        })
        .collect();
    let add = add_reaction(chips.len(), cx);
    let each: Vec<String> = chips
        .iter()
        .map(|c| words::reaction_spoken(&c.emoji, c.count, c.mine))
        .collect();
    let summary = words::reactions_summary(&each);
    Some(Reactions {
        chips,
        add,
        a11y_label: words::REACTIONS.to_owned(),
        summary,
    })
}

/// Whether you may add a reaction to a message with `emoji` different
/// reactions already (none too: the hover toolbar offers the first,
/// §9.6): not where you can't react, disabled saying why at 20 (§8.8.5).
pub(super) fn add_reaction(emoji: usize, cx: &Context<'_>) -> AddReaction {
    if !cx.may_react {
        AddReaction::NotAllowed
    } else if words::reactions_full(emoji) {
        AddReaction::Full {
            why: words::REACTIONS_FULL.to_owned(),
        }
    } else {
        AddReaction::Offered
    }
}

/// The catalog's `thread_summary` as its line under the message shows it
/// (§9.6 "Thread summary"): "3 replies", "Last reply 2 h ago" and up to
/// three faces of who replied. None until it has a reply.
pub(super) fn thread_line(root: MessageId, cx: &Context<'_>) -> Option<ThreadLine> {
    let summary = cx.messages.thread(root)?;
    if summary.reply_count == 0 {
        return None;
    }
    let count_label = words::replies(summary.reply_count);
    let (last_label, a11y_label) = if summary.last_reply_at_ms > 0 {
        let (short, spoken) = cx.calendar.ago(summary.last_reply_at_ms, cx.now_ms);
        (
            words::last_reply(&short),
            words::thread_spoken(&count_label, &spoken),
        )
    } else {
        (String::new(), count_label.clone())
    };
    Some(ThreadLine {
        thread: summary.thread,
        faces: summary
            .recent_authors
            .iter()
            .take(3)
            .map(|id| cx.face(*id))
            .collect(),
        count_label,
        last_label,
        a11y_label,
    })
}

/// A system message's event and its sentence in pieces ("Ada joined
/// #general."): the person (a link to their profile), the words, and the
/// message pinned (a link to it).
pub(super) fn system(m: &ChatMessage, cx: &Context<'_>) -> (SystemEvent, Vec<SystemPart>) {
    let name = SystemPart::Name {
        person: m.author_id,
        name: cx.people.name(m.author_id),
    };
    match &m.kind {
        MessageKind::Pinned { message } => {
            let (pinned, link, end) = words::pinned();
            (
                SystemEvent::Pinned { message: *message },
                vec![
                    name,
                    SystemPart::Text(pinned.to_owned()),
                    SystemPart::Link {
                        message: *message,
                        text: link.to_owned(),
                    },
                    SystemPart::Text(end.to_owned()),
                ],
            )
        }
        _ => (
            SystemEvent::Joined,
            vec![name, SystemPart::Text(words::joined(cx.channel_name))],
        ),
    }
}

/// A system message's sentence in one piece.
pub(super) fn sentence(parts: &[SystemPart]) -> String {
    parts
        .iter()
        .map(|part| match part {
            SystemPart::Name { name, .. } => name.as_str(),
            SystemPart::Text(text) | SystemPart::Link { text, .. } => text.as_str(),
        })
        .collect()
}
