//! The parts of a message row (docs/04 §9.6 "Message row" and the parts after it), drawn from
//! the theme so screens only say what each part shows. The virtual list ([`crate::virtual_list`])
//! draws the plate around each row (its hover fill, the keyboard's ring, its place in the set);
//! these draw what is on it.
//!
//! - [`message_row`]: the avatar column (the avatar, a continuation's time on hover, or a
//!   system message's icon) beside the content column, with the row's tint (mentions you,
//!   yours on its way, failed, jumped to) and its spacing (§9.6, §6).
//! - [`name_line`]: the author's name, the time (`message-time` variant: after the name, or
//!   first in a `size-time-lead` column) with its full date as a tooltip, and the marks after
//!   it (sent, pinned, saved, "(edited)"); [`message_marks`]: a continuation's marks, under its
//!   body.
//! - [`message_body`]: rich text as 9.3 draws it (bold, italic, strikethrough, inline code,
//!   links, mention pills, spoilers, lists, quotes, code blocks), or jumbo emoji.
//! - [`code_block`]: a code block with its language and a copy button on hover.
//! - [`reply_quote`], [`tombstone`], [`send_note`], [`thread_line`], [`link_card`],
//!   [`system_line`] and [`reactions_bar`]: the other parts, in the order a row stacks them.
//! - [`typing_line`]: the line under the list saying who is typing.
//!
//! Plain text is not in the accessibility tree (§11.3): the list item's label says the whole
//! message, so these parts add only what can be pressed (links, chips) and the reactions
//! toolbar. Everything that can be pressed is a Tab stop (the reactions bar one stop, its chips
//! roving); links in running text are Tab stops of their own, marked `bg-pressed` while they
//! hold keyboard focus.
//!
//! A part's children are named with plain ids: GPUI scopes an id by its parents' ids, so the
//! row's id (the screen's, made once per message) is the only one built per message.

mod body;
mod code;
mod jumbo;
mod line;
mod link;
mod name_line;
mod parts;
mod preview;
mod reactions;
mod row;
mod spoiler;
mod system;
mod typing;

pub use body::{BodyBlock, BodyLine, ItemMarker, Marks, MessageBody, Run, message_body};
pub use code::{CodeBlock, code_block};
pub use name_line::{MessageMarks, NameLine, message_marks, name_line};
pub use parts::{
    LinkCard, ReplyQuote, SendNote, SendNoteLine, ThreadLine, Tombstone, link_card, reply_quote,
    send_note, thread_line, tombstone,
};
pub use reactions::{OnPick, ReactionsBar, reactions_bar};
pub use row::{Lead, MessageRow, RowTint, message_row};
pub use system::{SystemLine, SystemPiece, SystemText, system_line};
pub use typing::{TypingLine, typing_line};

use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, FocusHandle, Window};

/// What a press on a part does (jump to a message, open a link, try again).
pub type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// A Tab stop kept from frame to frame, known by `key` under `path` (the ids of the parts it is
/// in, outermost first, below the element drawing it): the same handle each frame, so focus
/// stays on it. A part's children are named with plain ids (GPUI scopes them by their parents'),
/// so this allocates nothing.
pub(crate) fn keyed_focus(
    path: &[ElementId],
    key: ElementId,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    keyed_state(path, key, window, cx, |_, cx| {
        cx.focus_handle().tab_stop(true)
    })
    .read(cx)
    .clone()
}

/// State kept from frame to frame while its part is drawn, known by `key` under `path` (as
/// [`keyed_focus`]); `init` makes it the first time. Notifying it draws its view again.
pub(crate) fn keyed_state<S: 'static>(
    path: &[ElementId],
    key: ElementId,
    window: &mut Window,
    cx: &mut App,
    init: impl FnOnce(&mut Window, &mut Context<S>) -> S,
) -> Entity<S> {
    match path.split_first() {
        Some((head, rest)) => window.with_id(head.clone(), |window| {
            keyed_state(rest, key, window, cx, init)
        }),
        None => window.use_keyed_state(key, cx, init),
    }
}
