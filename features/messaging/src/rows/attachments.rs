//! A message's attachments (docs/04 §9.6 "Attachments"): the image grid and the file cards,
//! between the body and the link cards. Batch 1b fills this in; until then it draws nothing.

use gpui::{AnyElement, App, Window};

use super::Acts;
use super::cache::PreparedMessage;

/// The attachments of message `m` (none: nothing drawn).
pub fn draw(
    _m: &PreparedMessage,
    _acts: &Acts,
    _window: &mut Window,
    _cx: &mut App,
) -> Option<AnyElement> {
    None
}
