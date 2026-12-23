//! The bench's message row, drawn from the kit's message parts as the live list draws them
//! (`kizuna_ui_kit::message`, S4): the first of a run by one author with its avatar
//! (`size-avatar-message`) and name line, with `space-message-group` above; the rest with their
//! time in the avatar's column, shown on hover. The body is one plain line, as the history's
//! messages are, and some rows carry what live channels show (G52): every ninth a reply quote
//! (above its body), every thirteenth a code block after its line, every fifth a reactions bar
//! of one or two chips (under it). Each message's parts are put together once, as the live
//! list's row cache does.
//!
//! The text comes from the kit tests' made-up history (`list_support/history.rs`, v1's own),
//! so every position reads as it did in v1; v1's rows had none of the extras, so these frames
//! do more than v1's did, judged against the same floor.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, IntoElement as _, ParentElement as _, SharedString};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::chip::reaction_chip;
use kizuna_ui_kit::message::{
    BodyBlock, Lead, Marks, Run, message_body, message_row, name_line, reactions_bar, reply_quote,
};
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
    /// The message it replies to: its author, excerpt and spoken label.
    reply: Option<[SharedString; 3]>,
    /// Its reactions: each emoji, its name and count; and the bar's label.
    reactions: Option<(SharedString, Arc<[Chip]>)>,
}

/// A reaction: its emoji, its name and its count.
type Chip = (SharedString, SharedString, u32);

/// Every how many rows carry a reply quote, a code block and reactions (G52).
const REPLY_EVERY: usize = 9;
const CODE_EVERY: usize = 13;
const REACTIONS_EVERY: usize = 5;

/// The code a row with a code block shows.
const CODE: &str =
    "fn main() {\n    let list = VirtualList::new(100_000);\n    list.scroll_to_latest();\n}";

/// The reactions a row with them carries (one or two of these).
const REACTIONS: [(&str, &str); 2] = [("🎉", "party popper"), ("👍", "thumbs up")];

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
                let label = format!("{}, {}, {}", m.author, m.time, m.text).into();
                let line = BodyBlock::line(&[Run {
                    text: m.text.into(),
                    marks: Marks::default(),
                }]);
                let blocks: Arc<[BodyBlock]> = if position % CODE_EVERY == 7 {
                    Arc::from([
                        line,
                        BodyBlock::Code {
                            lang: "rust".into(),
                            text: CODE.into(),
                        },
                    ])
                } else {
                    Arc::from([line])
                };
                let reply = (position % REPLY_EVERY == 4).then(|| {
                    let original = history::message(position.saturating_sub(3));
                    let label = format!("Replying to {}: {}", original.author, original.text);
                    [
                        SharedString::from(original.author),
                        SharedString::from(original.text),
                        SharedString::from(label),
                    ]
                });
                let reactions = (position % REACTIONS_EVERY == 2).then(|| {
                    let chips: Vec<_> = REACTIONS
                        .iter()
                        .take(1 + position % 2)
                        .zip(1_u32..)
                        .map(|((emoji, name), n)| {
                            (SharedString::from(*emoji), SharedString::from(*name), n * 3)
                        })
                        .collect();
                    (SharedString::from("Reactions"), Arc::from(chips))
                });
                Prepared {
                    label,
                    id: format!("m{position}").into(),
                    time: SharedString::from(m.time),
                    blocks,
                    reply,
                    reactions,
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
    let Some((author, person)) = p.first.clone() else {
        let row = message_row(p.id.clone(), Lead::Time(p.time.clone()));
        return Row::new(p.label.clone(), parts(row, &p));
    };
    let lead = Lead::Avatar(
        avatar("avatar", &person)
            .avatar_size(AvatarSize::Message)
            .decorative()
            .into_any_element(),
    );
    let row = message_row(p.id.clone(), lead).child(name_line(
        "name",
        author,
        p.time.clone(),
        p.time.clone(),
    ));
    Row::new(p.label.clone(), parts(row, &p)).space_before(cx.theme().space.message_group)
}

/// `row` with its reply quote, body and reactions, in the live list's order.
fn parts(
    mut row: kizuna_ui_kit::message::MessageRow,
    p: &Prepared,
) -> kizuna_ui_kit::message::MessageRow {
    if let Some([author, excerpt, label]) = &p.reply {
        row = row.child(reply_quote(
            "reply",
            Person::new(author, author.clone()),
            excerpt.clone(),
            label.clone(),
        ));
    }
    row = row.child(message_body("body", p.blocks.clone()));
    if let Some((label, chips)) = &p.reactions {
        let mut bar = reactions_bar("reactions", label.clone());
        for (emoji, name, count) in chips.iter() {
            let id = SharedString::from(format!("reaction-{emoji}"));
            bar = bar.chip(
                name.clone(),
                reaction_chip(id, emoji.clone(), name.clone(), *count),
            );
        }
        row = row.child(bar);
    }
    row
}
