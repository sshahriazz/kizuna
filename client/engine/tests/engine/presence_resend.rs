//! Your presence choice sent again (G65), scripted: on each connection
//! the server didn't resume, so do not disturb never lapses there.

use kizuna_client_core::backend::{IdentityCommand, PresenceChange, PresenceState};
use kizuna_client_engine::IdentityIntent;

use super::identity::identity;
use crate::support::*;

/// Your presence choice is sent again on every connection the server
/// didn't resume (it forgets it once you have no connection for long), so
/// do not disturb never lapses on the server while the picker shows it;
/// a resumed session keeps it, and nothing chosen sends nothing.
#[test]
fn your_presence_choice_goes_again_on_each_new_connection() {
    let set_presence =
        |c: &Command| matches!(c, Command::Identity(IdentityCommand::SetPresence(_)));
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    assert!(
        !script.take_sent().iter().any(|(_, c)| set_presence(c)),
        "nothing chosen: nothing sent"
    );

    let dnd = PresenceChange {
        state: Some(PresenceState::Dnd),
        dnd_until_ms: Some(9_000),
        invisible: Some(false),
        away: None,
    };
    e.handle(identity(IdentityIntent::SetPresence { change: dnd }), at(2));
    // This device went away later: kept with the choice.
    let away = PresenceChange {
        away: Some(true),
        ..PresenceChange::default()
    };
    e.handle(
        identity(IdentityIntent::SetPresence { change: away }),
        at(3),
    );
    script.take_sent();

    script.say(Event::Welcome(welcome(true)));
    e.poll(at(4));
    let again: Vec<Command> = script
        .take_sent()
        .into_iter()
        .map(|(_, c)| c)
        .filter(set_presence)
        .collect();
    let both = PresenceChange {
        away: Some(true),
        ..dnd
    };
    assert_eq!(
        again,
        [Command::Identity(IdentityCommand::SetPresence(both))]
    );

    // A resumed session: the server still has it.
    let mut resumed = welcome(true);
    resumed.start = SessionStart::Resumed;
    script.say(Event::Welcome(resumed));
    e.poll(at(5));
    assert!(!script.take_sent().iter().any(|(_, c)| set_presence(c)));

    // Back online: the next new connection says so, not do not disturb.
    let online = PresenceChange {
        state: Some(PresenceState::Online),
        ..PresenceChange::default()
    };
    e.handle(
        identity(IdentityIntent::SetPresence { change: online }),
        at(6),
    );
    script.take_sent();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(7));
    let again: Vec<Command> = script
        .take_sent()
        .into_iter()
        .map(|(_, c)| c)
        .filter(set_presence)
        .collect();
    let now = PresenceChange {
        state: Some(PresenceState::Online),
        dnd_until_ms: None,
        invisible: Some(false),
        away: Some(true),
    };
    assert_eq!(
        again,
        [Command::Identity(IdentityCommand::SetPresence(now))]
    );
}
