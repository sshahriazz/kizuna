//! Access (C20), scripted: what the person may do, fetched and fetched
//! again when the server says it changed (with the screening, and the
//! channel list if asked for); roles, bans and channels' lists kept from
//! answers and events; each change checked first by the contract's rules;
//! what a signed-in connection fetches again, and what signing out
//! forgets. Each answer and push marks exactly the topics whose state it
//! changed.

use kizuna_client_core::backend::access::limits;
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, Allowed, BackendError, Ban, Bans, BansQuery, Because,
    ChannelPermissions, ConversationCommand, DeleteWindow, Denied, EffectivePermissions, HeldRole,
    Push, Refusal, Reply, Role, RoleDraft, Roles, RulesScreening, Subject, WorkspaceGrant,
    WorkspaceId,
};
use kizuna_client_engine::{AccessIntent, Intent, Outcome, Topic};

use crate::support::*;

fn access(intent: AccessIntent) -> Intent {
    Intent::Access(intent)
}

fn answer(r: AccessReply) -> Result<Reply, BackendError> {
    Ok(Reply::Access(r))
}

fn team() -> WorkspaceId {
    id("team")
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

fn permissions() -> EffectivePermissions {
    EffectivePermissions {
        workspace: team(),
        owner: false,
        my_position: 1,
        capabilities: vec!["manage_invites".into()],
        denied: vec![Denied {
            name: "kick_members".into(),
            because: Because::TimedOut,
            until_ms: Some(9),
        }],
        channels: vec![ChannelPermissions {
            channel: ch("general"),
            allowed: vec!["view".into(), "post".into()],
            denied: Vec::new(),
        }],
    }
}

fn screening() -> RulesScreening {
    RulesScreening {
        workspace: team(),
        enabled: true,
        rules_channel: Some(ch("rules")),
        awaiting: true,
        agreed_at_ms: None,
    }
}

/// `intent` went as one command, `want`; loading shows and its answer
/// `reply` is kept.
fn fetched(
    e: &mut Engine,
    script: &Script,
    intent: AccessIntent,
    want: AccessCommand,
    reply: AccessReply,
) {
    let Outcome::Sent(id) = e.handle(access(intent), at(1)) else {
        panic!("sent")
    };
    assert_eq!(sent_one(script), (id, Command::Access(want)));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Access(team())]);
    script.say(Event::Reply(id, answer(reply)));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Access(team())]);
}

#[test]
fn what_the_person_may_do_is_fetched_again_when_the_server_says_it_changed() {
    let (mut e, script) = signed_in();
    assert!(
        !e.access().may(team(), "manage_invites").is_yes(),
        "not yet"
    );
    fetched(
        &mut e,
        &script,
        AccessIntent::FetchPermissions { workspace: team() },
        AccessCommand::FetchEffectivePermissions { workspace: team() },
        AccessReply::Permissions(permissions()),
    );
    assert_eq!(e.access().may(team(), "manage_invites"), Allowed::Yes);
    assert_eq!(
        e.access().may(team(), "kick_members").why_not(),
        Some(Because::TimedOut.explain())
    );
    assert!(e.access().may_in(team(), ch("general"), "post").is_yes());
    fetched(
        &mut e,
        &script,
        AccessIntent::FetchRulesScreening { workspace: team() },
        AccessCommand::FetchRulesScreening { workspace: team() },
        AccessReply::Screening(screening()),
    );

    // Told: both go again; the channel list too, once asked for.
    e.handle(Intent::FetchChannels { workspace: team() }, at(3));
    script.take_sent();
    e.poll(at(3));
    let changed = Push::Access(AccessPush::PermissionsChanged { workspace: team() });
    script.say(Event::Pushed(changed.clone()));
    assert_eq!(
        e.poll(at(4)).topics,
        [Topic::Outbox, Topic::Access(team())],
        "loading (the channels were loading already)"
    );
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert_eq!(
        sent,
        [
            Command::Conversation(ConversationCommand::FetchChannels { workspace: team() }),
            Command::Access(AccessCommand::FetchEffectivePermissions { workspace: team() }),
            Command::Access(AccessCommand::FetchRulesScreening { workspace: team() }),
        ]
    );
    // Somewhere nothing is loaded: nothing to fetch.
    let elsewhere = AccessPush::PermissionsChanged {
        workspace: id("attic"),
    };
    script.say(Event::Pushed(Push::Access(elsewhere)));
    assert!(e.poll(at(5)).topics.is_empty());
    assert!(script.take_sent().is_empty());
}

#[test]
fn each_change_is_checked_first_by_the_contract_s_rules() {
    let (mut e, script) = signed_in();
    let refused = |why: &str| Outcome::Refused(Refusal::Invalid(why.into()));
    let draft = RoleDraft {
        workspace: team(),
        name: "  ".into(),
        colour: None,
        mentionable: false,
        hoist: false,
    };
    let twice = vec![
        HeldRole {
            role: id("mod"),
            until_ms: None,
        };
        2
    ];
    let cases = [
        (AccessIntent::CreateRole { draft }, limits::BAD_ROLE_NAME),
        (
            AccessIntent::ReorderRoles {
                workspace: team(),
                order: vec![id("mod"), id("mod")],
            },
            limits::BAD_ORDER,
        ),
        (
            AccessIntent::SetMemberRoles {
                workspace: team(),
                person: id("kai"),
                roles: twice,
            },
            limits::BAD_HELD,
        ),
        (
            AccessIntent::Grant {
                grant: WorkspaceGrant {
                    workspace: team(),
                    capability: "fly".into(),
                    to: Subject::Role(id("mod")),
                    until_ms: None,
                },
            },
            limits::UNKNOWN_CAPABILITY,
        ),
        (
            AccessIntent::BanMember {
                workspace: team(),
                person: id("kai"),
                reason: "x".repeat(limits::REASON_MAX + 1),
                delete_messages: DeleteWindow::None,
            },
            limits::REASON_TOO_LONG,
        ),
    ];
    for (intent, why) in cases {
        assert_eq!(e.handle(access(intent), at(1)), refused(why));
    }
    assert!(script.take_sent().is_empty(), "nothing went");
    quiet(&mut e, at(1));
    let more = AccessIntent::FetchMoreBans { workspace: team() };
    assert_eq!(
        e.handle(access(more), at(1)),
        Outcome::Unchanged,
        "no page yet"
    );

    // A change goes once; its answer changes what is loaded.
    let roles = Roles {
        workspace: team(),
        roles: vec![role("member", 0)],
        grants: Vec::new(),
        my_position: i32::MAX,
    };
    fetched(
        &mut e,
        &script,
        AccessIntent::FetchRoles { workspace: team() },
        AccessCommand::FetchRoles { workspace: team() },
        AccessReply::Roles(roles),
    );
    let draft = RoleDraft {
        workspace: team(),
        name: "Helpers".into(),
        colour: Some(0x00_AA_BB),
        mentionable: true,
        hoist: true,
    };
    let make = AccessIntent::CreateRole {
        draft: draft.clone(),
    };
    let Outcome::Sent(made) = e.handle(access(make), at(3)) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script),
        (made, Command::Access(AccessCommand::CreateRole(draft)))
    );
    assert_eq!(e.poll(at(3)).topics, [Topic::Outbox]);
    script.say(Event::Reply(
        made,
        answer(AccessReply::Role(role("helpers", 1))),
    ));
    assert_eq!(e.poll(at(4)).topics, [Topic::Outbox, Topic::Access(team())]);
    let names: Vec<&str> = e
        .access()
        .roles(team())
        .map(|r| r.roles.iter().map(|r| r.name.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(names, ["helpers", "member"]);
    // Heard again (another device's event): nothing changed.
    script.say(Event::Pushed(Push::Access(AccessPush::RoleCreated(role(
        "helpers", 1,
    )))));
    assert!(e.poll(at(5)).topics.is_empty());
}

fn role(name: &str, position: i32) -> Role {
    Role {
        id: id(name),
        workspace: team(),
        name: name.into(),
        colour: None,
        position,
        is_base: position == 0,
        hoist: false,
        mentionable: false,
        member_count: 0,
    }
}

fn ban(person: &str, at: i64) -> Ban {
    Ban {
        workspace: team(),
        person: id(person),
        reason: String::new(),
        banned_by: Some(ada()),
        banned_at_ms: at,
        lifted_at_ms: None,
        username: person.into(),
        display_name: person.into(),
        deleted_messages: 0,
    }
}

#[test]
fn bans_page_in_are_fetched_again_on_reconnecting_and_forgotten_on_signing_out() {
    let (mut e, script) = signed_in();
    let first = Bans {
        workspace: team(),
        bans: vec![ban("noah", 5)],
        more: true,
        total: 2,
        timeouts: Vec::new(),
    };
    fetched(
        &mut e,
        &script,
        AccessIntent::FetchBans { workspace: team() },
        AccessCommand::FetchBans(BansQuery::first(team())),
        AccessReply::Bans(first),
    );
    let more = AccessIntent::FetchMoreBans { workspace: team() };
    let Outcome::Sent(next) = e.handle(access(more.clone()), at(3)) else {
        panic!("sent")
    };
    let after = BansQuery {
        workspace: team(),
        before: Some((5, id("noah"))),
        limit: 0,
    };
    assert_eq!(
        sent_one(&script),
        (next, Command::Access(AccessCommand::FetchBans(after)))
    );
    assert_eq!(
        e.handle(access(more), at(3)),
        Outcome::Unchanged,
        "one on its way"
    );
    e.poll(at(3));
    let last = Bans {
        workspace: team(),
        bans: vec![ban("omar", 1)],
        more: false,
        total: 2,
        timeouts: Vec::new(),
    };
    script.say(Event::Reply(next, answer(AccessReply::Bans(last))));
    assert_eq!(e.poll(at(4)).topics, [Topic::Outbox, Topic::Access(team())]);
    let who = |e: &Engine| -> Vec<String> {
        e.access()
            .bans(team())
            .map(|b| b.bans.iter().map(|b| b.username.clone()).collect())
            .unwrap_or_default()
    };
    assert_eq!(who(&e), ["noah", "omar"]);
    script.say(Event::Pushed(Push::Access(AccessPush::MemberBanned(ban(
        "lena", 6,
    )))));
    assert_eq!(e.poll(at(5)).topics, [Topic::Access(team())]);
    assert_eq!(who(&e), ["lena", "noah", "omar"]);

    // A reconnect: the first page again; signing out forgets it.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(6));
    let sent = script.take_sent();
    assert!(
        sent.iter()
            .any(|(_, c)| *c == Command::Access(AccessCommand::FetchBans(BansQuery::first(team())))),
        "{sent:?}"
    );
    e.handle(Intent::SignOut, at(7));
    let topics = e.poll(at(7)).topics;
    assert!(topics.contains(&Topic::Access(team())), "{topics:?}");
    assert!(e.access().bans(team()).is_none());
}
