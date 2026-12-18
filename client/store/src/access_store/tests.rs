use kizuna_client_core::backend::{
    AccessLevel, AccessPush, AccessReply, BackendError, Ban, ChannelAccessChange,
    ChannelAccessEntry, ChannelMute, ChannelPermissions, Denied, Member, MemberGroup, MemberPage,
    MemberRoles, PresenceState, Push, Refusal, Reply, RoleDeleted, Subject, Timeout,
    WorkspaceGrant,
};

use super::*;
use crate::test_id as id;

fn role(name: &str, position: i32, hoist: bool) -> Role {
    Role {
        id: id(name),
        workspace: id("garden"),
        name: name.into(),
        colour: None,
        position,
        is_base: position == 0,
        hoist,
        mentionable: false,
        member_count: 0,
    }
}

fn roles() -> Roles {
    Roles {
        workspace: id("garden"),
        roles: vec![
            role("member", 0, false),
            role("admin", 2, true),
            role("mod", 1, true),
        ],
        grants: vec![grant("manage_roles", "admin")],
        my_position: 2,
    }
}

fn grant(capability: &str, to: &str) -> WorkspaceGrant {
    WorkspaceGrant {
        workspace: id("garden"),
        capability: capability.into(),
        to: Subject::Role(id(to)),
        until_ms: None,
    }
}

fn answer(reply: AccessReply) -> Result<Reply, BackendError> {
    Ok(Reply::Access(reply))
}

fn push(push: AccessPush) -> Push {
    Push::Access(push)
}

fn names(a: &Access) -> Vec<&str> {
    a.roles(id("garden"))
        .map(|r| r.roles.iter().map(|r| r.name.as_str()).collect())
        .unwrap_or_default()
}

fn permissions() -> EffectivePermissions {
    EffectivePermissions {
        workspace: id("garden"),
        owner: false,
        my_position: 1,
        capabilities: vec!["manage_invites".into()],
        denied: vec![Denied {
            name: "ban_members".into(),
            because: Because::TimedOut,
            until_ms: Some(9),
        }],
        channels: vec![ChannelPermissions {
            channel: id("general"),
            allowed: vec!["view".into()],
            denied: Vec::new(),
        }],
    }
}

#[test]
fn roles_and_grants_follow_answers_and_events() {
    let mut a = Access::default();
    assert!(a.asked(1, Fetch::Roles(id("garden"))));
    assert!(
        !a.asked(2, Fetch::Roles(id("garden"))),
        "loading shows already"
    );
    assert_eq!(
        a.replied(1, &answer(AccessReply::Roles(roles()))),
        Some(id("garden"))
    );
    assert_eq!(names(&a), ["admin", "mod", "member"], "most senior first");
    assert!(a.fetching(Fetch::Roles(id("garden"))));
    a.replied(2, &answer(AccessReply::Roles(roles())));
    assert!(!a.fetching(Fetch::Roles(id("garden"))));

    let made = role("helper", 1, false);
    assert!(a.pushed(&push(AccessPush::RoleCreated(made))).is_some());
    assert_eq!(names(&a), ["admin", "helper", "mod", "member"]);
    let mut renamed = role("mod", 1, true);
    renamed.name = "Moderator".into();
    a.pushed(&push(AccessPush::RoleUpdated(renamed)));
    assert_eq!(names(&a), ["admin", "helper", "Moderator", "member"]);

    a.replied(
        3,
        &answer(AccessReply::Granted(grant("kick_members", "mod"))),
    );
    a.replied(
        4,
        &answer(AccessReply::Granted(grant("kick_members", "mod"))),
    );
    let granted = |a: &Access| a.roles(id("garden")).map(|r| r.grants.len());
    assert_eq!(granted(&a), Some(2), "the same grant once");
    let held = MemberRoles {
        workspace: id("garden"),
        person: id("mei"),
        roles: vec![HeldRole {
            role: id("admin"),
            until_ms: None,
        }],
    };
    a.pushed(&push(AccessPush::RoleAssigned(held)));
    assert_eq!(a.held(id("garden"), id("mei")).len(), 1);
    assert_eq!(
        a.top_role(id("garden"), &[id("mod"), id("admin")])
            .map(|r| r.name.as_str()),
        Some("admin")
    );

    // A deleted role leaves its grants and those who held it.
    let gone = RoleDeleted {
        workspace: id("garden"),
        role: id("admin"),
    };
    a.replied(5, &answer(AccessReply::RoleDeleted(gone)));
    assert_eq!(names(&a), ["helper", "Moderator", "member"]);
    assert_eq!(granted(&a), Some(1));
    assert!(a.held(id("garden"), id("mei")).is_empty());
    a.pushed(&push(AccessPush::GrantRemoved(grant(
        "kick_members",
        "mod",
    ))));
    assert_eq!(granted(&a), Some(0));
}

#[test]
fn a_fetch_failing_keeps_why_and_an_answer_nobody_waits_for_is_dropped() {
    let mut a = Access::default();
    a.asked(1, Fetch::Bans(id("garden")));
    let no = Err(BackendError::Refused(Refusal::Forbidden("No.".into())));
    assert_eq!(a.replied(1, &no), Some(id("garden")));
    assert_eq!(a.error(Fetch::Bans(id("garden"))), Some("No."));
    assert_eq!(a.replied(2, &answer(AccessReply::Roles(roles()))), None);
    assert!(a.roles(id("garden")).is_none(), "not asked: dropped");
}

#[test]
fn permissions_say_what_may_be_done_and_go_stale_when_told() {
    let mut a = Access::default();
    let w = id("garden");
    assert!(!a.may(w, "manage_invites").is_yes(), "not loaded: no");
    a.asked(1, Fetch::Permissions(w));
    a.replied(1, &answer(AccessReply::Permissions(permissions())));
    assert!(a.may(w, "manage_invites").is_yes());
    assert_eq!(
        a.may(w, "ban_members"),
        Allowed::No {
            because: Because::TimedOut,
            until_ms: Some(9)
        }
    );
    assert!(a.may_in(w, id("general"), "view").is_yes());
    assert!(!a.may_in(w, id("general"), "post").is_yes());

    // Told it changed: fetched again (and the screening, once loaded).
    let changed = push(AccessPush::PermissionsChanged { workspace: w });
    assert_eq!(a.pushed(&changed), None, "nothing shown changed yet");
    assert_eq!(
        a.take_stale(),
        [Fetch::Permissions(w)],
        "the screening isn't loaded"
    );
    let screening = RulesScreening {
        workspace: w,
        enabled: true,
        rules_channel: None,
        awaiting: true,
        agreed_at_ms: None,
    };
    a.pushed(&push(AccessPush::RulesScreeningUpdated(screening)));
    a.asked(2, Fetch::Permissions(w));
    a.pushed(&changed);
    assert_eq!(
        a.take_stale(),
        [Fetch::Screening(w)],
        "permissions: one on its way"
    );
    a.asked(3, Fetch::Screening(w));
    assert_eq!(
        a.replied(2, &answer(AccessReply::Permissions(permissions()))),
        Some(w)
    );
    assert_eq!(a.take_stale(), [Fetch::Permissions(w)], "now");
    assert!(a.take_stale().is_empty());
    let elsewhere = push(AccessPush::PermissionsChanged {
        workspace: id("attic"),
    });
    assert_eq!(a.pushed(&elsewhere), None, "nothing loaded there");
}

#[test]
fn a_channel_s_list_and_mutes_follow_changes() {
    let mut a = Access::default();
    let fetch = Fetch::ChannelAccess {
        workspace: id("garden"),
        channel: id("general"),
    };
    a.asked(1, fetch);
    let list = ChannelAccess {
        workspace: id("garden"),
        channel: id("general"),
        is_private: false,
        entries: vec![ChannelAccessEntry {
            who: Subject::Role(id("member")),
            level: AccessLevel::Post,
            until_ms: None,
        }],
        mutes: Vec::new(),
    };
    a.replied(1, &answer(AccessReply::ChannelAccess(list)));
    let change = ChannelAccessChange {
        workspace: id("garden"),
        channel: id("general"),
        who: Subject::Role(id("member")),
        level: None,
        member_count: 0,
        until_ms: None,
        is_private: true,
    };
    a.pushed(&push(AccessPush::ChannelAccessRemoved(change)));
    let now = a.channel_access(id("general"));
    assert!(now.is_some_and(|l| l.entries.is_empty() && l.is_private));
    let mute = ChannelMute {
        workspace: id("garden"),
        channel: id("general"),
        person: id("mei"),
        until_ms: Some(5),
        reason: String::new(),
        set_by: Some(id("ada")),
    };
    a.replied(2, &answer(AccessReply::Mute(mute)));
    assert_eq!(
        a.channel_access(id("general")).map(|l| l.mutes.len()),
        Some(1)
    );
    assert_eq!(a.reconnected(), [fetch]);
    assert!(a.forget(id("garden")));
    assert!(a.channel_access(id("general")).is_none());
}

fn ban(person: &str, at: i64) -> Ban {
    Ban {
        workspace: id("garden"),
        person: id(person),
        reason: String::new(),
        banned_by: Some(id("ada")),
        banned_at_ms: at,
        lifted_at_ms: None,
        username: person.into(),
        display_name: person.into(),
        deleted_messages: 0,
    }
}

fn bans(list: Vec<Ban>, more: bool, total: u32) -> AccessReply {
    AccessReply::Bans(Bans {
        workspace: id("garden"),
        bans: list,
        more,
        total,
        timeouts: Vec::new(),
    })
}

#[test]
fn bans_page_in_and_follow_bans_lifts_and_timeouts() {
    let mut a = Access::default();
    let w = id("garden");
    a.asked(1, Fetch::Bans(w));
    a.replied(1, &answer(bans(vec![ban("noah", 3)], true, 2)));
    a.asked(2, Fetch::MoreBans(w));
    a.replied(2, &answer(bans(vec![ban("omar", 1)], false, 2)));
    let who = |a: &Access| {
        a.bans(w).map(|b| {
            (
                b.bans
                    .iter()
                    .map(|b| b.username.clone())
                    .collect::<Vec<_>>(),
                b.total,
            )
        })
    };
    assert_eq!(who(&a), Some((vec!["noah".into(), "omar".into()], 2)));
    a.pushed(&push(AccessPush::MemberBanned(ban("lena", 4))));
    assert_eq!(
        who(&a),
        Some((vec!["lena".into(), "noah".into(), "omar".into()], 3))
    );
    let mut lifted = ban("noah", 3);
    lifted.lifted_at_ms = Some(5);
    a.replied(3, &answer(AccessReply::Ban(lifted)));
    assert_eq!(who(&a), Some((vec!["lena".into(), "omar".into()], 2)));

    let timeout = Timeout {
        workspace: w,
        person: id("mei"),
        until_ms: Some(9),
        reason: String::new(),
        set_by: Some(id("ada")),
    };
    a.pushed(&push(AccessPush::MemberTimedOut(timeout.clone())));
    assert_eq!(a.bans(w).map(|b| b.timeouts.len()), Some(1));
    let ended = Timeout {
        until_ms: None,
        ..timeout
    };
    a.replied(4, &answer(AccessReply::Timeout(ended)));
    assert_eq!(a.bans(w).map(|b| b.timeouts.len()), Some(0));
    assert_eq!(a.reconnected(), [Fetch::Bans(w)]);
    assert_eq!(a.clear(), [w]);
    assert!(a.bans(w).is_none());
}

fn member(name: &str, roles: &[&str], group: Option<&str>) -> Member {
    Member {
        person: id(name),
        username: name.into(),
        display_name: name.into(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: roles.iter().map(|r| id(r)).collect(),
        role_until_ms: Some(vec![None; roles.len()]),
        group: group.map(id),
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

fn listed(groups: &[MemberListGroup<'_>]) -> Vec<(String, u32, Vec<String>)> {
    groups
        .iter()
        .map(|g| {
            let who = g.members.iter().map(|m| m.username.clone()).collect();
            (g.label.to_owned(), g.total, who)
        })
        .collect()
}

#[test]
fn members_group_under_their_most_senior_hoisted_role() {
    let r = roles().roles;
    let presence = |p: PersonId| {
        if p == id("omar") {
            PresenceState::Online
        } else {
            PresenceState::Offline
        }
    };
    // Grouped here: roles in position order, "Members" last; online first.
    let page = MemberPage {
        members: vec![
            member("lena", &["mod"], None),
            member("mei", &["mod", "admin"], None),
            member("noah", &[], None),
            member("omar", &["mod"], None),
        ],
        total: 4,
        groups: Vec::new(),
    };
    let groups = member_list_groups(&page, &r, presence);
    assert_eq!(
        listed(&groups),
        [
            ("admin".into(), 1, vec!["mei".into()]),
            ("mod".into(), 2, vec!["omar".into(), "lena".into()]),
            (MEMBERS.into(), 1, vec!["noah".into()]),
        ]
    );
    // A grouped page: the server's groups and totals.
    let page = MemberPage {
        members: vec![
            member("mei", &["admin"], Some("admin")),
            member("noah", &[], None),
        ],
        total: 9,
        groups: vec![
            MemberGroup {
                role: Some(id("admin")),
                total: 3,
            },
            MemberGroup {
                role: None,
                total: 6,
            },
        ],
    };
    let groups = member_list_groups(&page, &r, presence);
    assert_eq!(
        listed(&groups),
        [
            ("admin".into(), 3, vec!["mei".into()]),
            (MEMBERS.into(), 6, vec!["noah".into()]),
        ]
    );
}
