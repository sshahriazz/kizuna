use super::*;
use crate::backend::{ChannelId, Id, WorkspaceId};

fn ws() -> WorkspaceId {
    Id::from_u128(1)
}

fn role(n: u128, position: i32, is_base: bool) -> Role {
    Role {
        id: Id::from_u128(n),
        workspace: ws(),
        name: format!("role {n}"),
        colour: None,
        position,
        is_base,
        hoist: false,
        mentionable: false,
        member_count: 0,
    }
}

#[test]
fn a_role_is_checked_by_the_contracts_rules() {
    let mut draft = RoleDraft {
        workspace: ws(),
        name: "  Design ".into(),
        colour: Some(0x00FF_8800),
        mentionable: true,
        hoist: false,
    };
    assert_eq!(draft.check(), Ok(()));
    draft.colour = Some(0x0100_0000);
    assert_eq!(draft.check(), Err(limits::BAD_COLOUR));
    draft.name = "   ".into();
    assert_eq!(draft.check(), Err(limits::BAD_ROLE_NAME), "the name first");

    let mut change = RoleChange::of(Id::from_u128(2));
    assert_eq!(change.check(), Ok(()), "nothing to check");
    change.colour = Some(None);
    assert_eq!(change.check(), Ok(()), "taking the colour away");
    change.name = Some("x".repeat(limits::ROLE_NAME_MAX + 1));
    assert_eq!(change.check(), Err(limits::BAD_ROLE_NAME));
}

#[test]
fn held_roles_and_orders_name_each_role_once() {
    let held = |n| HeldRole {
        role: Id::from_u128(n),
        until_ms: None,
    };
    assert_eq!(check_held(&[held(1), held(2)]), Ok(()));
    assert_eq!(check_held(&[held(1), held(1)]), Err(limits::BAD_HELD));
    let many: Vec<HeldRole> = (0..=limits::HELD_MAX as u128).map(held).collect();
    assert_eq!(check_held(&many), Err(limits::BAD_HELD));
    assert_eq!(check_held(&[]), Ok(()), "none: only the base role");

    let ids: Vec<RoleId> = vec![Id::from_u128(1), Id::from_u128(2)];
    assert_eq!(check_order(&ids), Ok(()));
    assert_eq!(
        check_order(&[Id::from_u128(1), Id::from_u128(1)]),
        Err(limits::BAD_ORDER)
    );
}

#[test]
fn a_grant_names_a_capability_the_contract_has() {
    let mut grant = WorkspaceGrant {
        workspace: ws(),
        capability: "pin_messages".into(),
        to: Subject::Role(Id::from_u128(2)),
        until_ms: None,
    };
    assert_eq!(grant.check(), Ok(()));
    grant.capability = "fly".into();
    assert_eq!(grant.check(), Err(limits::UNKNOWN_CAPABILITY));
    assert_eq!(Subject::Person(Id::from_u128(3)).role(), None);
}

#[test]
fn the_top_role_is_the_most_senior_held_but_never_the_base() {
    let roles = [role(1, 2, false), role(2, 1, false), role(3, 0, true)];
    let held = |ns: &[u128]| {
        ns.iter()
            .map(|n| Id::from_u128(*n))
            .collect::<Vec<RoleId>>()
    };
    assert_eq!(
        top_role(&roles, &held(&[2, 1])).map(|r| r.position),
        Some(2)
    );
    assert_eq!(
        top_role(&roles, &held(&[2, 3])).map(|r| r.position),
        Some(1)
    );
    assert_eq!(top_role(&roles, &held(&[3])), None, "the base role alone");
    let mut list = Roles {
        workspace: ws(),
        roles: vec![role(3, 0, true), role(2, 1, false), role(1, 2, false)],
        grants: Vec::new(),
        my_position: 2,
    };
    list.sort();
    let positions: Vec<i32> = list.roles.iter().map(|r| r.position).collect();
    assert_eq!(positions, [2, 1, 0], "most senior first, the base last");
    assert_eq!(list.base().map(|r| r.id), Some(Id::from_u128(3)));
}

#[test]
fn automod_changes_are_checked_words_first() {
    let mut change = AutomodChange::of(ws());
    assert_eq!(change.check(), Ok(()));
    change.new_member_minutes = Some(0);
    assert_eq!(change.check(), Err(limits::BAD_NEW_MEMBER_MINUTES));
    change.words = Some(vec![" ".into()]);
    assert_eq!(change.check(), Err(limits::BAD_WORDS), "the words first");
    change.words = Some(vec!["Spam".into(), "spam".into()]);
    change.new_member_minutes = Some(limits::NEW_MEMBER_MINUTES_MAX);
    assert_eq!(change.check(), Ok(()));
}

#[test]
fn a_reason_is_trimmed_and_at_most_512_characters() {
    assert_eq!(reason("  spam "), Ok("spam"));
    assert_eq!(
        reason(&"x".repeat(limits::REASON_MAX + 1)),
        Err(limits::REASON_TOO_LONG)
    );
    assert_eq!(ends(0), None);
    assert_eq!(ends(5), Some(5));
}

#[test]
fn an_access_list_takes_changes_and_mutes() {
    let channel: ChannelId = Id::from_u128(9);
    let base = Subject::Role(Id::from_u128(3));
    let ada = Subject::Person(Id::from_u128(7));
    let mut list = ChannelAccess {
        workspace: ws(),
        channel,
        is_private: false,
        entries: vec![ChannelAccessEntry {
            who: ada,
            level: AccessLevel::Manage,
            until_ms: None,
        }],
        mutes: Vec::new(),
    };
    let change = |who, level| ChannelAccessChange {
        workspace: ws(),
        channel,
        who,
        level,
        member_count: 1,
        until_ms: None,
        is_private: false,
    };
    assert!(list.apply(&change(base, Some(AccessLevel::Post))));
    assert_eq!(
        list.entries.first().map(|e| e.who),
        Some(base),
        "roles first"
    );
    assert!(
        !list.apply(&change(base, Some(AccessLevel::Post))),
        "so already"
    );
    assert!(list.apply(&change(ada, None)));
    assert_eq!(list.entry(ada), None, "taken off");
    let elsewhere = ChannelAccessChange {
        channel: Id::from_u128(10),
        ..change(ada, Some(AccessLevel::See))
    };
    assert!(!list.apply(&elsewhere), "another channel's");

    let mute = ChannelMute {
        workspace: ws(),
        channel,
        person: Id::from_u128(7),
        until_ms: Some(100),
        reason: "spam".into(),
        set_by: None,
    };
    assert!(list.apply_mute(&mute));
    assert_eq!(list.mutes.len(), 1);
    assert!(list.apply_mute(&ChannelMute {
        until_ms: None,
        ..mute
    }));
    assert!(list.mutes.is_empty(), "unmuted");
    assert_eq!(
        AccessLevel::from_wire(AccessLevel::Post.to_wire()),
        Some(AccessLevel::Post)
    );
    assert!(MuteFor::Hour.ms() > 0 && TimeoutFor::Week.ms() > TimeoutFor::Day.ms());
}

#[test]
fn allowed_actions_say_why_not() {
    let channel: ChannelId = Id::from_u128(9);
    let denied = |name: &str, because, until_ms| Denied {
        name: name.into(),
        because,
        until_ms,
    };
    let p = EffectivePermissions {
        workspace: ws(),
        owner: false,
        my_position: 0,
        capabilities: vec!["manage_invites".into()],
        denied: vec![denied("ban_members", Because::TimedOut, Some(50))],
        channels: vec![ChannelPermissions {
            channel,
            allowed: vec!["view".into()],
            denied: vec![denied("post", Because::Muted, Some(70))],
        }],
    };
    assert!(p.may("manage_invites").is_yes());
    assert_eq!(
        p.may("ban_members"),
        Allowed::No {
            because: Because::TimedOut,
            until_ms: Some(50)
        }
    );
    assert_eq!(
        p.may_in(channel, "post").why_not(),
        Some(Because::Muted.explain())
    );
    assert!(p.may_in(channel, "view").is_yes());
    assert_eq!(
        p.may_in(Id::from_u128(10), "view"),
        Allowed::No {
            because: Because::NotGranted,
            until_ms: None
        },
        "a channel not seen"
    );
    assert_eq!(
        p.may("manage_roles").why_not(),
        Some(Because::NotGranted.explain())
    );
}

#[test]
fn the_next_bans_page_is_after_the_last() {
    let ban = Ban {
        workspace: ws(),
        person: Id::from_u128(7),
        reason: String::new(),
        banned_by: None,
        banned_at_ms: 40,
        lifted_at_ms: None,
        username: "kai".into(),
        display_name: "Kai".into(),
        deleted_messages: 0,
    };
    let mut page = Bans {
        workspace: ws(),
        bans: vec![ban],
        more: true,
        total: 2,
        timeouts: Vec::new(),
    };
    assert_eq!(
        page.next(10).and_then(|q| q.before),
        Some((40, Id::from_u128(7)))
    );
    page.more = false;
    assert_eq!(page.next(10), None);
    assert_eq!(BansQuery::first(ws()).before, None);
}
