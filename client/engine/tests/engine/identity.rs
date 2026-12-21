//! Identity (C19), scripted: the person's profile, status, layout and
//! presence, whose presence shows, and finding people. Each intent sends
//! the command spelled out here, checked first by the contract's rules;
//! each answer and push marks exactly the topics whose state it changed.

use kizuna_client_core::backend::layout::{BAD_WIDTH, SIDEBAR_MIN};
use kizuna_client_core::backend::people::BAD_QUERY;
use kizuna_client_core::backend::{
    CustomStatus, ErrorCode, IdentityCommand, IdentityReply, LayoutPatch, LayoutState, PersonFound,
    Presence, PresenceChange, PresenceState, Profile, ProfilePatch, Push, Refusal, Reply,
};
use kizuna_client_engine::{IdentityIntent, Intent, Notice, Outcome, Topic};

use super::retry::api;
use crate::support::commands;
use crate::support::*;

pub(super) fn identity(intent: IdentityIntent) -> Intent {
    Intent::Identity(intent)
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

fn reply(r: IdentityReply) -> Result<Reply, kizuna_client_core::backend::BackendError> {
    Ok(Reply::Identity(r))
}

#[test]
fn profile_and_status_changes_go_checked_and_their_answer_is_kept() {
    let (mut e, script) = signed_in();
    let mut blank = ProfilePatch::default();
    blank.0.display_name = Some("   ".into());
    let why = blank.check().unwrap_err();
    assert_eq!(
        e.handle(
            identity(IdentityIntent::UpdateProfile { patch: blank }),
            at(1)
        ),
        Outcome::Refused(Refusal::Invalid(why.into()))
    );
    assert!(script.take_sent().is_empty(), "nothing went");

    let mut rename = ProfilePatch::default();
    rename.0.display_name = Some("Ada O.".into());
    let Outcome::Sent(asked) = e.handle(
        identity(IdentityIntent::UpdateProfile {
            patch: rename.clone(),
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script),
        (
            asked,
            Command::Identity(IdentityCommand::UpdateProfile(rename))
        )
    );
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox]);
    let renamed = Profile::new(ada(), "ada", "Ada O.");
    script.say(Event::Reply(
        asked,
        reply(IdentityReply::Profile(renamed.clone())),
    ));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Outbox, Topic::People]);
    assert!(update.notices.contains(&Notice::Replied(
        asked,
        reply(IdentityReply::Profile(renamed.clone()))
    )));
    assert_eq!(e.people().me(), Some(&renamed));

    // A status already over is refused here; one that isn't goes.
    let over = CustomStatus {
        emoji: String::new(),
        text: "Lunch".into(),
        expires_at_ms: Some(5),
    };
    assert!(matches!(
        e.handle(
            identity(IdentityIntent::SetStatus {
                status: over,
                now_ms: 10
            }),
            at(3)
        ),
        Outcome::Refused(_)
    ));
    let lunch = CustomStatus {
        emoji: String::new(),
        text: "Lunch".into(),
        expires_at_ms: Some(50),
    };
    assert!(matches!(
        e.handle(
            identity(IdentityIntent::SetStatus {
                status: lunch.clone(),
                now_ms: 10,
            }),
            at(3),
        ),
        Outcome::Sent(_)
    ));
    assert_eq!(
        sent_one(&script).1,
        Command::Identity(IdentityCommand::SetStatus(lunch))
    );
    e.poll(at(3));
    // Someone else's profile changed: pushed.
    script.say(Event::Pushed(Push::ProfileUpdated(Profile::new(
        id("mei"),
        "mei",
        "Mei Chen",
    ))));
    assert_eq!(e.poll(at(4)).topics, [Topic::People]);
    assert_eq!(e.people().name(id("mei")), "Mei Chen");
}

#[test]
fn the_layout_shows_at_once_and_a_refused_change_goes_back() {
    let (mut e, script) = signed_in();
    let width = |w: u32| {
        let mut patch = LayoutPatch::default();
        let mut set = LayoutState::default();
        set.0.sidebar_width = Some(w);
        patch.0.set = Some(set.0);
        patch
    };
    assert_eq!(
        e.handle(
            identity(IdentityIntent::UpdateLayout {
                patch: width(SIDEBAR_MIN - 1)
            }),
            at(1)
        ),
        Outcome::Refused(Refusal::Invalid(BAD_WIDTH.into()))
    );
    let Outcome::Sent(id) = e.handle(
        identity(IdentityIntent::UpdateLayout { patch: width(300) }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Identity(IdentityCommand::UpdateLayout(width(300)))
    );
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Layout]);
    assert_eq!(e.layout().layout().sidebar_width, Some(300));
    assert_eq!(
        e.handle(
            identity(IdentityIntent::UpdateLayout { patch: width(300) }),
            at(2)
        ),
        Outcome::Unchanged,
        "so already"
    );
    script.say(Event::Reply(id, Err(api(ErrorCode::Invalid))));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Layout]);
    assert_eq!(e.layout().layout().sidebar_width, None, "the server's");

    // Another device's change, whole.
    let mut theirs = LayoutState::default();
    theirs.0.sidebar_width = Some(260);
    theirs.0.version = 2;
    script.say(Event::Pushed(Push::LayoutUpdated(theirs)));
    assert_eq!(e.poll(at(3)).topics, [Topic::Layout]);
    assert_eq!(e.layout().layout().sidebar_width, Some(260));

    // Nobody signed in: nothing to change.
    let (mut e, _) = signed_out();
    assert_eq!(
        e.handle(
            identity(IdentityIntent::UpdateLayout { patch: width(300) }),
            at(1)
        ),
        Outcome::Unchanged
    );
}

fn watch(people: &[&str]) -> Intent {
    identity(IdentityIntent::WatchPresence {
        people: people.iter().map(|p| id(p)).collect(),
    })
}

fn presence(name: &str, state: PresenceState) -> Presence {
    Presence {
        person: id(name),
        state,
        dnd_until_ms: None,
        invisible: false,
    }
}

#[test]
fn presence_is_watched_whole_and_sent_again_on_every_connection() {
    let (mut e, script) = signed_in();
    assert_eq!(
        e.handle(watch(&["mei", "noah", "mei"]), at(1)),
        Outcome::Done
    );
    assert_eq!(
        e.handle(watch(&["mei", "noah"]), at(1)),
        Outcome::Unchanged,
        "the same set"
    );
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Presence]);
    let (set, went) = sent_one(&script);
    assert_eq!(
        went,
        commands::subscribe_presence(vec![id("mei"), id("noah")])
    );
    script.say(Event::Reply(
        set,
        reply(IdentityReply::Presences(vec![presence(
            "mei",
            PresenceState::Online,
        )])),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Presence]);
    assert_eq!(e.presences().shown(id("mei"), 0), PresenceState::Online);
    assert_eq!(e.presences().shown(id("noah"), 0), PresenceState::Offline);
    script.say(Event::Pushed(Push::PresenceChanged(presence(
        "noah",
        PresenceState::Idle,
    ))));
    assert_eq!(e.poll(at(3)).topics, [Topic::Presence]);
    assert_eq!(e.presences().shown(id("noah"), 0), PresenceState::Idle);

    // A new connection: the server forgot the set; it goes again.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(4));
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(sent.contains(&commands::subscribe_presence(vec![id("mei"), id("noah")])));

    // The person's own: checked, sent, its answer kept.
    assert!(matches!(
        e.handle(
            identity(IdentityIntent::SetPresence {
                change: PresenceChange {
                    state: Some(PresenceState::Offline),
                    ..PresenceChange::default()
                }
            }),
            at(5)
        ),
        Outcome::Refused(_)
    ));
    let dnd = PresenceChange {
        state: Some(PresenceState::Dnd),
        ..PresenceChange::default()
    };
    let Outcome::Sent(set_mine) =
        e.handle(identity(IdentityIntent::SetPresence { change: dnd }), at(5))
    else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Identity(IdentityCommand::SetPresence(dnd))
    );
    e.poll(at(5));
    let mine = presence("ada", PresenceState::Dnd);
    script.say(Event::Reply(set_mine, reply(IdentityReply::Presence(mine))));
    assert_eq!(e.poll(at(6)).topics, [Topic::Outbox, Topic::Presence]);
    assert_eq!(e.presences().get(ada()), Some(&mine));

    // Signing out forgets it all.
    e.handle(Intent::SignOut, at(7));
    assert!(e.poll(at(7)).topics.contains(&Topic::Presence));
    assert!(e.presences().watching().is_empty());
}

/// The set waiting to go again goes as watched now; one superseded is
/// answered with its failure instead.
#[test]
fn only_the_latest_presence_set_goes_again() {
    let (mut e, script) = signed_in();
    e.handle(watch(&["mei"]), at(0));
    e.poll(at(0));
    let (first, _) = sent_one(&script);
    let down = api(ErrorCode::Unavailable);
    script.say(Event::Reply(first, Err(down.clone())));
    e.poll(at(10));
    assert!(script.take_sent().is_empty(), "held");
    e.poll(at(1_010));
    assert_eq!(
        sent_one(&script),
        (first, commands::subscribe_presence(vec![id("mei")]))
    );
    script.say(Event::Reply(first, Err(down.clone())));
    e.poll(at(1_020));
    // Watching changed while it waits: the new set goes; the old one is
    // answered with its failure, not sent again.
    e.handle(watch(&["noah"]), at(1_030));
    e.poll(at(1_030));
    let (second, went) = sent_one(&script);
    assert_ne!(first, second);
    assert_eq!(went, commands::subscribe_presence(vec![id("noah")]));
    let update = e.poll(at(10_000));
    assert!(update.notices.contains(&Notice::Replied(first, Err(down))));
    assert!(script.take_sent().is_empty(), "not sent again");
}

#[test]
fn people_are_found_and_learnt() {
    let (mut e, script) = signed_in();
    assert_eq!(
        e.handle(
            identity(IdentityIntent::SearchPeople {
                query: " ".into(),
                workspace: None,
                limit: 0
            }),
            at(1)
        ),
        Outcome::Refused(Refusal::Invalid(BAD_QUERY.into()))
    );
    let Outcome::Sent(search) = e.handle(
        identity(IdentityIntent::SearchPeople {
            query: " mei ".into(),
            workspace: Some(id("team")),
            limit: 5,
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Identity(IdentityCommand::SearchPeople {
            query: "mei".into(),
            workspace: Some(id("team")),
            limit: 5,
        })
    );
    e.poll(at(1));
    let found = PersonFound {
        profile: Profile::new(id("mei"), "mei", "Mei Chen"),
        member: false,
        invited: true,
    };
    script.say(Event::Reply(
        search,
        reply(IdentityReply::People(vec![found])),
    ));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Outbox, Topic::People]);
    assert_eq!(e.people().name(id("mei")), "Mei Chen");
}

fn watch_for(watcher: &'static str, people: &[&str]) -> Intent {
    identity(IdentityIntent::WatchPresenceFor {
        watcher,
        people: people.iter().map(|p| id(p)).collect(),
    })
}

/// Parts of the app that come and go on their own each say whom they
/// show; the union goes as one set, and shrinks as each one stops.
#[test]
fn named_watchers_share_one_presence_set() {
    let (mut e, script) = signed_in();
    assert_eq!(e.handle(watch_for("strip", &["ada"]), at(1)), Outcome::Done);
    assert_eq!(e.handle(watch(&["mei"]), at(1)), Outcome::Done);
    assert_eq!(
        e.handle(watch_for("strip", &["ada"]), at(1)),
        Outcome::Unchanged,
        "the same"
    );
    assert!(e.poll(at(1)).topics.contains(&Topic::Presence));
    assert_eq!(
        sent_one(&script).1,
        commands::subscribe_presence(vec![id("mei"), id("ada")])
    );
    assert_eq!(e.handle(watch_for("card", &["noah"]), at(2)), Outcome::Done);
    e.poll(at(2));
    assert_eq!(
        sent_one(&script).1,
        commands::subscribe_presence(vec![id("mei"), id("noah"), id("ada")])
    );
    // The card closed: noah goes from the set; the others stay.
    assert_eq!(e.handle(watch_for("card", &[]), at(3)), Outcome::Done);
    e.poll(at(3));
    assert_eq!(
        sent_one(&script).1,
        commands::subscribe_presence(vec![id("mei"), id("ada")])
    );
    // The app's own set emptied: the strip's is still watched.
    e.handle(watch(&[]), at(4));
    e.poll(at(4));
    assert_eq!(
        sent_one(&script).1,
        commands::subscribe_presence(vec![id("ada")])
    );
}

/// Someone shown in full is asked for again even if known, once at a
/// time; the signed-in person's answer fills in what their sign-in left
/// out.
#[test]
fn a_profile_shown_in_full_is_asked_for_again() {
    let (mut e, script) = signed_in();
    let refresh = |person: &str| {
        identity(IdentityIntent::FetchProfiles {
            people: vec![id(person)],
            again: true,
        })
    };
    assert_eq!(e.handle(refresh("ada"), at(1)), Outcome::Done);
    assert_eq!(
        e.handle(refresh("ada"), at(1)),
        Outcome::Unchanged,
        "already on its way"
    );
    assert!(e.poll(at(1)).topics.contains(&Topic::People));
    let (asked, went) = sent_one(&script);
    assert_eq!(went, commands::profiles(vec![ada()]));
    assert_eq!(
        e.handle(refresh("ada"), at(2)),
        Outcome::Unchanged,
        "its answer isn't in"
    );
    let mut mine = Profile::new(ada(), "ada", "Ada Okafor");
    mine.title = "Engineer".into();
    mine.status = Some(CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: None,
    });
    script.say(Event::Reply(
        asked,
        reply(IdentityReply::Profiles(vec![mine.clone()])),
    ));
    assert!(e.poll(at(3)).topics.contains(&Topic::People));
    assert_eq!(e.people().me(), Some(&mine));
    // Answered: may be asked for again.
    assert_eq!(e.handle(refresh("ada"), at(4)), Outcome::Done);
    e.poll(at(4));
    script.take_sent();
    // Without `again`, only those not known go.
    let want = identity(IdentityIntent::FetchProfiles {
        people: vec![ada(), id("mei")],
        again: false,
    });
    assert_eq!(e.handle(want, at(5)), Outcome::Done);
    e.poll(at(5));
    assert_eq!(sent_one(&script).1, commands::profiles(vec![id("mei")]));
}
