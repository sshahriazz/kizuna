//! A message's attachments (docs/04 §9.6 "Attachments"), between the body and the link cards:
//! the session's [`block`], which every screen that shows files draws with.

use gpui::{AnyElement, App, ElementId, Window};
use kizuna_session::attachments::block;

use super::Acts;
use super::cache::PreparedMessage;

/// The attachments of message `m` (none: nothing drawn).
pub fn draw(
    m: &PreparedMessage,
    acts: &Acts,
    _window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    block(
        ElementId::Name("attachments".into()),
        &m.row.attachments,
        acts.screen(),
        cx,
    )
}
