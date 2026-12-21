//! Each row's signature: a hash of everything its row shows, worked out
//! without building it. A row whose key and signature are unchanged is
//! the same row, so a refresh rebuilds and remeasures only the rows whose
//! signature moved (and builds only those in the window).

use std::hash::{DefaultHasher, Hash, Hasher};

use kizuna_client_core::backend::{ChatMessage, MessageId, MessageKind, PersonId};
use kizuna_client_store::{Delivery, Outgoing};

use super::context::Context;
use super::dates::{ago_bucket, label_bucket};
use super::spine::Slot;
use crate::body::Mention;

/// The signature of `slot`'s row (a leaving row keeps the one it had; the
/// view passes it in).
pub(super) fn of(slot: &Slot<'_>, cx: &Context<'_>) -> u64 {
    let mut h = DefaultHasher::new();
    cx.base.hash(&mut h);
    slot.key().hash(&mut h);
    match slot {
        Slot::Top(edge) => edge.hash(&mut h),
        Slot::Day(day) => label_bucket(*day, cx.today).hash(&mut h),
        Slot::NewMessages | Slot::Leaving { .. } => {}
        Slot::Message { m, first, .. } => {
            first.hash(&mut h);
            message(m, cx, &mut h);
        }
        Slot::Local { o, first } => {
            first.hash(&mut h);
            local(o, cx, &mut h);
        }
    }
    h.finish()
}

/// A time's label, as it changes with the days.
fn time(at_ms: i64, cx: &Context<'_>, h: &mut DefaultHasher) {
    at_ms.hash(h);
    label_bucket(cx.calendar.day(at_ms), cx.today).hash(h);
}

/// A person as a row shows them.
fn person(id: PersonId, cx: &Context<'_>, h: &mut DefaultHasher) {
    id.hash(h);
    cx.profile(id)
        .map(|p| (&p.display_name, &p.username, p.avatar, p.picture_colour))
        .hash(h);
}

fn message(m: &ChatMessage, cx: &Context<'_>, h: &mut DefaultHasher) {
    person(m.author_id, cx, h);
    time(m.created_at_ms, cx, h);
    std::mem::discriminant(&m.kind).hash(h);
    match &m.kind {
        MessageKind::Text(body) => {
            body.text().hash(h);
            for mention in body.form().mentions() {
                mention_words(*mention, cx, h);
            }
        }
        MessageKind::Joined => {}
        MessageKind::Pinned { message } => message.hash(h),
        MessageKind::Unreadable | MessageKind::Deleted => {}
    }
    m.edited_at_ms.hash(h);
    m.pinned.hash(h);
    cx.saved(m.id).hash(h);
    m.from_thread.hash(h);
    cx.mentions_you(m).hash(h);
    if let Some(original) = m.reply_to {
        quote(original, cx, h);
    }
    for r in &m.reactions {
        (&r.emoji, r.count, r.me).hash(h);
    }
    for card in &m.link_cards {
        (&card.url, &card.site, &card.title, &card.description).hash(h);
    }
    super::attachments::sign(&m.attachments, cx.files, h);
    if let Some(thread) = cx.messages.thread(m.id) {
        (thread.thread, thread.reply_count).hash(h);
        if thread.last_reply_at_ms > 0 {
            ago_bucket(thread.last_reply_at_ms, cx.now_ms).hash(h);
        }
        for author in &thread.recent_authors {
            person(*author, cx, h);
        }
    }
}

/// A mention's words, and whether it pings you.
fn mention_words(mention: Mention, cx: &Context<'_>, h: &mut DefaultHasher) {
    let shown = cx.mention(mention);
    (shown.words, shown.you).hash(h);
}

/// The original a reply quotes, as its line shows it.
fn quote(id: MessageId, cx: &Context<'_>, h: &mut DefaultHasher) {
    id.hash(h);
    let Some(original) = cx.original(id) else {
        return;
    };
    person(original.author_id, cx, h);
    std::mem::discriminant(&original.kind).hash(h);
    if let MessageKind::Text(body) = &original.kind {
        body.text().hash(h);
        for mention in body.form().mentions() {
            mention_words(*mention, cx, h);
        }
    }
}

fn local(o: &Outgoing, cx: &Context<'_>, h: &mut DefaultHasher) {
    person(o.author, cx, h);
    time(o.written_at_ms, cx, h);
    o.body.text().hash(h);
    for mention in o.body.form().mentions() {
        mention_words(*mention, cx, h);
    }
    match &o.delivery {
        Delivery::Sending => 0_u8.hash(h),
        Delivery::Queued => 1_u8.hash(h),
        Delivery::Failed(why) => (2_u8, why.message()).hash(h),
        Delivery::Held(_) => 3_u8.hash(h),
        Delivery::Rejected(why) => (4_u8, why).hash(h),
    }
    if let Some(original) = o.options.reply_to {
        quote(original, cx, h);
    }
    let files = super::build::local_files(o, cx);
    super::attachments::sign(&files, cx.files, h);
}
