//! Jumping to the first unread (G48), scripted: the page around it is
//! loaded in one go, however far back it is.

use kizuna_client_core::backend::Push;
use kizuna_client_engine::{Intent, Outcome, ReadStateIntent};

use super::readstate::{loaded, readstate, state};
use crate::support::*;

/// G48: jumping to the first unread message loads the page around it
/// (the seq after the last read), however far back it is, in one page;
/// once on its way, or with nothing unread, nothing more is asked.
#[test]
fn jumping_to_the_first_unread_loads_the_page_around_it() {
    use kizuna_client_core::backend::{HistoryAnchor, MessagingCommand};

    let (mut e, script) = loaded(vec![state("general", 3, 0, 0)]);
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head(
        "general", 900,
    ))));
    e.poll(at(3));
    let jump = Intent::JumpToFirstUnread {
        channel: ch("general"),
    };
    assert_eq!(
        e.handle(jump.clone(), at(4)),
        Outcome::Unchanged,
        "not open"
    );
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(4),
    );
    let viewing = readstate(ReadStateIntent::Viewing {
        channel: Some(ch("general")),
    });
    e.handle(viewing, at(4));
    e.poll(at(4));
    script.take_sent();

    assert_eq!(e.handle(jump.clone(), at(5)), Outcome::Done);
    e.poll(at(5));
    let around: Vec<HistoryAnchor> = script
        .take_sent()
        .into_iter()
        .filter_map(|(_, c)| match c {
            Command::Messaging(MessagingCommand::FetchHistory { anchor, .. }) => Some(anchor),
            _ => None,
        })
        .collect();
    assert_eq!(
        around,
        [HistoryAnchor::AroundSeq(4)],
        "around the first unread"
    );
    assert_eq!(e.handle(jump, at(6)), Outcome::Unchanged, "on its way");

    // Somewhere with nothing unread: nothing to jump to.
    let random = Intent::JumpToFirstUnread {
        channel: ch("random"),
    };
    assert_eq!(e.handle(random, at(7)), Outcome::Unchanged);
}
