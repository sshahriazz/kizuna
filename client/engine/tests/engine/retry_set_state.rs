//! Set-state commands go again (owner D11, X01): a reaction, a pin, read
//! marks and the like only set a state, so the server running one twice
//! ends where running it once does. Failing as the server busy or down
//! (`UNAVAILABLE`, `RATE_LIMITED`, `INTERNAL`), one is held and goes again
//! under its own id, as a keyed one does; once a newer command for the
//! same state is asked (the reaction taken back), the held one is answered
//! with its failure instead, never undoing the newer. A change that does
//! more than set a state (muting a member: its end would move later)
//! still never goes again by itself.

use kizuna_client_core::backend::{
    AccessCommand, ErrorCode, MessagingCommand, MessagingReply, MuteFor, Reply,
};
use kizuna_client_engine::{AccessIntent, Intent, MessagingIntent, Notice, Outcome};

use super::retry::api;
use crate::support::*;

fn react(e: &mut Engine, add: bool, ms: u64) -> CommandId {
    let asked = e.handle(
        Intent::Messaging(MessagingIntent::React {
            channel: ch("general"),
            message: id("m1"),
            emoji: "👍".into(),
            add,
        }),
        at(ms),
    );
    let Outcome::Sent(sent) = asked else {
        panic!("sent, got {asked:?}")
    };
    e.poll(at(ms));
    sent
}

fn reaction(add: bool) -> Command {
    let (channel, message, emoji) = (ch("general"), id("m1"), "👍".to_owned());
    Command::Messaging(if add {
        MessagingCommand::AddReaction {
            channel,
            message,
            emoji,
        }
    } else {
        MessagingCommand::RemoveReaction {
            channel,
            message,
            emoji,
        }
    })
}

fn reacted(add: bool) -> Result<Reply, kizuna_client_core::backend::BackendError> {
    Ok(Reply::Messaging(MessagingReply::Reacted {
        changed: true,
        seq: 7,
        count: u32::from(add),
    }))
}

#[test]
fn a_reaction_the_server_couldn_t_take_goes_again_and_lands() {
    for code in [ErrorCode::Unavailable, ErrorCode::Internal] {
        let (mut e, script) = signed_in();
        let sent = react(&mut e, true, 0);
        assert_eq!(script.take_sent(), [(sent, reaction(true))]);

        script.say(Event::Reply(sent, Err(api(code))));
        let update = e.poll(at(10));
        assert!(update.notices.is_empty(), "held, nothing shows: {code:?}");
        assert_eq!(update.next_wake, Some(at(1_010)));
        assert_eq!(e.unanswered(), 1);

        e.poll(at(1_010));
        assert_eq!(
            script.take_sent(),
            [(sent, reaction(true))],
            "again, the same id"
        );
        script.say(Event::Reply(sent, reacted(true)));
        let update = e.poll(at(1_020));
        assert_eq!(update.notices, [Notice::Replied(sent, reacted(true))]);
        assert_eq!(e.unanswered(), 0);
    }
}

#[test]
fn a_held_reaction_taken_back_meanwhile_is_answered_and_never_undoes_it() {
    let (mut e, script) = signed_in();
    let on = react(&mut e, true, 0);
    script.say(Event::Reply(on, Err(api(ErrorCode::Unavailable))));
    e.poll(at(10));
    script.take_sent();

    // Taken back before it went again: the newer one goes, the older one
    // never again.
    let off = react(&mut e, false, 20);
    assert_eq!(script.take_sent(), [(off, reaction(false))]);
    let update = e.poll(at(1_010));
    assert!(script.take_sent().is_empty(), "never undoes the newer");
    assert_eq!(
        update.notices,
        [Notice::Replied(on, Err(api(ErrorCode::Unavailable)))],
        "its own failure is its answer"
    );

    // And a newer one asked while the older was on its way: the older's
    // failure is its answer at once.
    let again = react(&mut e, true, 2_000);
    let back = react(&mut e, false, 2_001);
    script.take_sent();
    script.say(Event::Reply(again, Err(api(ErrorCode::Unavailable))));
    let update = e.poll(at(2_010));
    assert_eq!(
        update.notices,
        [Notice::Replied(again, Err(api(ErrorCode::Unavailable)))]
    );
    assert!(e.unanswered() >= 1, "the newer still on its way: {back}");
}

#[test]
fn muting_a_member_still_never_goes_again_by_itself() {
    let (mut e, script) = signed_in();
    let asked = e.handle(
        Intent::Access(AccessIntent::MuteMember {
            channel: ch("general"),
            person: id("mei"),
            duration: MuteFor::Hour,
            reason: String::new(),
        }),
        at(0),
    );
    let Outcome::Sent(sent) = asked else {
        panic!("sent, got {asked:?}")
    };
    e.poll(at(0));
    let went = script.take_sent();
    assert!(matches!(
        went.as_slice(),
        [(_, Command::Access(AccessCommand::MuteMember { .. }))]
    ));
    script.say(Event::Reply(sent, Err(api(ErrorCode::Unavailable))));
    let update = e.poll(at(10));
    assert_eq!(
        update.notices,
        [Notice::Replied(sent, Err(api(ErrorCode::Unavailable)))]
    );
    e.poll(at(60_000));
    assert!(script.take_sent().is_empty());
}
