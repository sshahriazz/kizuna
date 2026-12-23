//! Access (C20): roles, channel access, moderation, permissions and
//! screening, out as the gateway expects and back as the app keeps them.

use kizuna_client_core::backend::{
    AccessCommand, AccessLevel, AccessPush, AccessReply, AutomodChange, BansQuery, Because,
    DeleteWindow, HeldRole, MuteFor, RoleChange, RoleDraft, ScreeningChange, Subject,
    WorkspaceGrant,
};
use kizuna_contract_access::{
    self as access, channel_access, moderation, permissions, roles, screening,
};
use kizuna_contract_envelope::Message as _;

use super::*;

const WS: [u8; 16] = [1; 16];
const ROLE: [u8; 16] = [2; 16];
const PERSON: [u8; 16] = [3; 16];
const CHANNEL: [u8; 16] = [4; 16];

fn c(command: AccessCommand) -> Command {
    Command::Access(command)
}

#[test]
fn role_commands_go_out_as_the_contract_has_them() {
    let draft = RoleDraft {
        workspace: id(&WS),
        name: "Editors".into(),
        colour: Some(0x0011_2233),
        mentionable: true,
        hoist: false,
    };
    let made: roles::CreateRole = sent(&c(AccessCommand::CreateRole(draft)), roles::CREATE_ROLE);
    assert_eq!(
        (made.name.as_str(), made.colour, made.mentionable),
        ("Editors", Some(0x0011_2233), true)
    );

    let mut change = RoleChange::of(id(&ROLE));
    change.colour = Some(None);
    let update: roles::UpdateRole = sent(&c(AccessCommand::UpdateRole(change)), roles::UPDATE_ROLE);
    assert!(update.clear_colour && update.colour.is_none() && update.name.is_none());

    let held: roles::SetMemberRoles = sent(
        &c(AccessCommand::SetMemberRoles {
            workspace: id(&WS),
            person: id(&PERSON),
            roles: vec![HeldRole {
                role: id(&ROLE),
                until_ms: Some(5),
            }],
        }),
        roles::SET_MEMBER_ROLES,
    );
    assert_eq!(
        held.roles,
        [roles::HeldRole {
            role_id: ROLE.to_vec(),
            until_ms: 5
        }]
    );

    let grant: roles::Grant = sent(
        &c(AccessCommand::Grant(WorkspaceGrant {
            workspace: id(&WS),
            capability: "kick_members".into(),
            to: Subject::Role(id(&ROLE)),
            until_ms: None,
        })),
        roles::GRANT,
    );
    assert_eq!(
        (grant.role_id, grant.principal_id, grant.until_ms),
        (ROLE.to_vec(), Vec::new(), 0)
    );
    let revoke: roles::Revoke = sent(
        &c(AccessCommand::Revoke {
            workspace: id(&WS),
            capability: "kick_members".into(),
            from: Subject::Person(id(&PERSON)),
        }),
        roles::REVOKE,
    );
    assert_eq!(
        (revoke.role_id, revoke.principal_id),
        (Vec::new(), PERSON.to_vec())
    );
}

fn wire_role(id: [u8; 16], name: &str, position: i32) -> access::Role {
    access::Role {
        id: id.to_vec(),
        workspace_id: WS.to_vec(),
        name: name.into(),
        colour: Some(0x00E5_484D),
        position,
        is_base: position == 0,
        ..access::Role::default()
    }
}

#[test]
fn roles_come_back_most_senior_first_for_the_workspace_asked() {
    let fetch = c(AccessCommand::FetchRoles { workspace: id(&WS) });
    let answer = access::Roles {
        roles: vec![wire_role([9; 16], "Member", 0), wire_role(ROLE, "Admin", 2)],
        grants: vec![roles::WorkspaceGrant {
            workspace_id: WS.to_vec(),
            capability: "kick_members".into(),
            principal_id: PERSON.to_vec(),
            ..roles::WorkspaceGrant::default()
        }],
        my_position: roles::OWNER_POSITION,
    };
    let Ok(Reply::Access(AccessReply::Roles(got))) =
        result(&fetch, yes(access::ROLES_TYPE, &answer))
    else {
        panic!("the roles")
    };
    let names: Vec<&str> = got.roles.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Admin", "Member"]);
    assert_eq!(got.workspace, id(&WS));
    assert_eq!(
        got.grants.first().map(|g| g.to),
        Some(Subject::Person(id(&PERSON)))
    );
    assert_eq!(
        result(&fetch, yes(roles::ROLE_TYPE, &answer)),
        Err(BackendError::NotUnderstood)
    );

    let revoke = c(AccessCommand::Revoke {
        workspace: id(&WS),
        capability: "kick_members".into(),
        from: Subject::Role(id(&ROLE)),
    });
    let gone = roles::WorkspaceGrant {
        workspace_id: WS.to_vec(),
        capability: "kick_members".into(),
        role_id: ROLE.to_vec(),
        ..roles::WorkspaceGrant::default()
    };
    assert!(matches!(
        result(&revoke, yes(roles::WORKSPACE_GRANT_TYPE, &gone)),
        Ok(Reply::Access(AccessReply::Revoked(g))) if g.until_ms.is_none()
    ));
}

#[test]
fn channel_access_goes_out_and_comes_back() {
    let set: access::SetChannelAccess = sent(
        &c(AccessCommand::SetChannelAccess {
            channel: id(&CHANNEL),
            to: Subject::Role(id(&ROLE)),
            level: AccessLevel::See,
            until_ms: None,
        }),
        access::SET_CHANNEL_ACCESS,
    );
    assert_eq!(set.level(), access::AccessLevel::See);
    assert_eq!(set.role_id, ROLE.to_vec());
    assert!(!set.only_add);
    let add: access::SetChannelAccess = sent(
        &c(AccessCommand::AddToChannel {
            channel: id(&CHANNEL),
            person: id(&PERSON),
            level: AccessLevel::Post,
        }),
        access::SET_CHANNEL_ACCESS,
    );
    assert!(add.only_add && add.role_id.is_empty());
    assert_eq!(add.principal_id, PERSON.to_vec());
    let mute: channel_access::MuteMember = sent(
        &c(AccessCommand::MuteMember {
            channel: id(&CHANNEL),
            person: id(&PERSON),
            duration: MuteFor::Day,
            reason: "spam".into(),
        }),
        channel_access::MUTE_MEMBER,
    );
    assert_eq!(mute.duration(), channel_access::MuteFor::Day);

    let remove = c(AccessCommand::RemoveChannelAccess {
        channel: id(&CHANNEL),
        from: Subject::Person(id(&PERSON)),
    });
    let removed = access::ChannelAccessChanged {
        workspace_id: WS.to_vec(),
        channel_id: CHANNEL.to_vec(),
        principal_id: PERSON.to_vec(),
        member_count: 3,
        is_private: true,
        ..access::ChannelAccessChanged::default()
    };
    let Ok(Reply::Access(AccessReply::ChannelAccessChanged(change))) =
        result(&remove, yes(access::CHANNEL_ACCESS_CHANGED_TYPE, &removed))
    else {
        panic!("changed")
    };
    assert_eq!(
        (change.level, change.who, change.member_count),
        (None, Subject::Person(id(&PERSON)), 3)
    );
    assert_eq!(
        pushed(access::CHANNEL_ACCESS_REMOVED, &removed.encode_to_vec()),
        Some(Push::Access(AccessPush::ChannelAccessRemoved(change)))
    );

    let list = channel_access::ChannelAccessList {
        workspace_id: WS.to_vec(),
        channel_id: CHANNEL.to_vec(),
        entries: vec![channel_access::ChannelAccessEntry {
            role_id: ROLE.to_vec(),
            level: access::AccessLevel::Post.into(),
            ..channel_access::ChannelAccessEntry::default()
        }],
        ..channel_access::ChannelAccessList::default()
    };
    let fetch = c(AccessCommand::FetchChannelAccess {
        channel: id(&CHANNEL),
    });
    let Ok(Reply::Access(AccessReply::ChannelAccess(got))) =
        result(&fetch, yes(channel_access::CHANNEL_ACCESS_LIST_TYPE, &list))
    else {
        panic!("its list")
    };
    assert_eq!(
        got.entry(Subject::Role(id(&ROLE))).map(|e| e.level),
        Some(AccessLevel::Post)
    );
}

#[test]
fn moderation_goes_out_and_comes_back() {
    let ban: moderation::BanMember = sent(
        &c(AccessCommand::BanMember {
            workspace: id(&WS),
            person: id(&PERSON),
            reason: "spam".into(),
            delete_messages: DeleteWindow::Day,
        }),
        moderation::BAN_MEMBER,
    );
    assert_eq!(ban.delete_messages(), moderation::DeleteWindow::Day);
    let page = BansQuery {
        before: Some((7, id(&PERSON))),
        ..BansQuery::first(id(&WS))
    };
    let fetch: moderation::FetchBans =
        sent(&c(AccessCommand::FetchBans(page)), moderation::FETCH_BANS);
    assert_eq!((fetch.before_ms, fetch.before_id), (7, PERSON.to_vec()));
    let mut words = AutomodChange::of(id(&WS));
    words.words = Some(Vec::new());
    let update: moderation::UpdateAutomod = sent(
        &c(AccessCommand::UpdateAutomod(words)),
        moderation::UPDATE_AUTOMOD,
    );
    assert!(update.set_words && update.words.is_empty() && update.new_member_minutes.is_none());

    let bans = moderation::Bans {
        bans: vec![moderation::Ban {
            workspace_id: WS.to_vec(),
            principal_id: PERSON.to_vec(),
            banned_at_ms: 9,
            username: "mei.chen".into(),
            ..moderation::Ban::default()
        }],
        total: 1,
        ..moderation::Bans::default()
    };
    let Ok(Reply::Access(AccessReply::Bans(got))) = result(
        &c(AccessCommand::FetchBans(page)),
        yes(moderation::BANS_TYPE, &bans),
    ) else {
        panic!("the bans")
    };
    assert_eq!(got.workspace, id(&WS));
    assert_eq!(
        got.bans.first().map(|b| (b.banned_by, b.lifted_at_ms)),
        Some((None, None))
    );
}

#[test]
fn permissions_and_screening_go_out_and_come_back() {
    let clear: screening::UpdateRulesScreening = sent(
        &c(AccessCommand::UpdateRulesScreening(ScreeningChange {
            rules_channel: Some(None),
            ..ScreeningChange::of(id(&WS))
        })),
        screening::UPDATE_RULES_SCREENING,
    );
    assert_eq!(clear.rules_channel_id, Some(Vec::new()));
    assert_eq!(clear.enabled, None);

    let answer = permissions::EffectivePermissions {
        workspace_id: WS.to_vec(),
        capabilities: vec!["manage_invites".into()],
        channels: vec![permissions::ChannelPermissions {
            channel_id: CHANNEL.to_vec(),
            allowed: vec!["view".into()],
            denied: vec![permissions::Denied {
                name: "post".into(),
                because: permissions::Because::RulesNotAgreed.into(),
                until_ms: 0,
            }],
        }],
        ..permissions::EffectivePermissions::default()
    };
    let Ok(Reply::Access(AccessReply::Permissions(got))) = result(
        &c(AccessCommand::FetchEffectivePermissions { workspace: id(&WS) }),
        yes(permissions::EFFECTIVE_PERMISSIONS_TYPE, &answer),
    ) else {
        panic!("the permissions")
    };
    assert_eq!(
        got.may_in(id(&CHANNEL), "post").why_not(),
        Some(Because::RulesNotAgreed.explain())
    );
    assert!(got.may("manage_invites").is_yes());
}

#[test]
fn access_events_come_back_and_bad_ids_are_skipped() {
    let changed = permissions::PermissionsChanged {
        workspace_id: WS.to_vec(),
    };
    assert_eq!(
        pushed(permissions::PERMISSIONS_CHANGED, &changed.encode_to_vec()),
        Some(Push::Access(AccessPush::PermissionsChanged {
            workspace: id(&WS)
        }))
    );
    let role = wire_role(ROLE, "Admin", 2);
    assert!(matches!(
        pushed(roles::ROLE_CREATED, &role.encode_to_vec()),
        Some(Push::Access(AccessPush::RoleCreated(r))) if r.colour == Some(0x00E5_484D)
    ));
    let bad = permissions::PermissionsChanged {
        workspace_id: vec![1, 2],
    };
    assert_eq!(
        pushed(permissions::PERMISSIONS_CHANGED, &bad.encode_to_vec()),
        None
    );
    assert_eq!(pushed("access.something_newer", &[]), None);
}
