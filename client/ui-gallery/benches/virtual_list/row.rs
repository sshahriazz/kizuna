//! The bench's message row, drawn from the kit's message parts as the live list draws them
//! (`kizuna_ui_kit::message`, S4): the first of a run by one author with its avatar
//! (`size-avatar-message`) and name line, with `space-message-group` above; the rest with their
//! time in the avatar's column, shown on hover. The body is one plain line, as the history's
//! messages are. Each message's parts are put together once, as the live list's row cache does.
//!
//! The text comes from the kit tests' made-up history (`list_support/history.rs`, v1's own),
//! so every position reads as it did in v1 and the frames compare with v1's floor.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, IntoElement as _, ParentElement as _, SharedString};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::message::{BodyBlock, Lead, Marks, Run, message_body, message_row, name_line};
use kizuna_ui_kit::virtual_list::Row;

use crate::history;

/// A message's parts, put together once (as the live list's row cache keeps them), so a frame
/// only builds elements.
#[derive(Clone)]
struct Prepared {
    label: SharedString,
    id: SharedString,
    time: SharedString,
    blocks: Arc<[BodyBlock]>,
    /// The first of a run: its author's name and who they are.
    first: Option<(SharedString, Person)>,
}

thread_local! {
    static PREPARED: RefCell<HashMap<usize, Prepared>> = RefCell::new(HashMap::new());
}

/// The parts of the message at `position`, made the first time it is asked for.
fn prepared(position: usize) -> Prepared {
    PREPARED.with(|cache| {
        cache
            .borrow_mut()
            .entry(position)
            .or_insert_with(|| {
                let m = history::message(position);
                Prepared {
                    label: format!("{}, {}, {}", m.author, m.time, m.text).into(),
                    id: format!("m{position}").into(),
                    time: SharedString::from(m.time),
                    blocks: Arc::from([BodyBlock::line(&[Run {
                        text: m.text.into(),
                        marks: Marks::default(),
                    }])]),
                    first: m.starts_group.then(|| {
                        (
                            SharedString::from(m.author),
                            Person::new(m.author, m.author),
                        )
                    }),
                }
            })
            .clone()
    })
}

/// The message at `position` (0 = oldest) as a list row.
pub fn message(position: usize, cx: &App) -> Row {
    let p = prepared(position);
    let body = message_body("body", p.blocks);
    let Some((author, person)) = p.first else {
        let row = message_row(p.id, Lead::Time(p.time)).child(body);
        return Row::new(p.label, row);
    };
    let lead = Lead::Avatar(
        avatar("avatar", &person)
            .avatar_size(AvatarSize::Message)
            .decorative()
            .into_any_element(),
    );
    let row = message_row(p.id, lead)
        .child(name_line("name", author, p.time.clone(), p.time))
        .child(body);
    Row::new(p.label, row).space_before(cx.theme().space.message_group)
}
