//! A channel's access and mutes, bans, timeouts, automod, permissions
//! and screening (C20).

use kizuna_contract_access::{channel_access, moderation, screening};

use super::*;
use crate::backend::{
    AccessLevel, AutomodChange, BansQuery, Because, ChannelDetails, DeleteWindow, Invite,
    MOCK_EPOCH_MS, MuteFor, ScreeningChange, TimeoutFor,
};

/// Someone else's community of four, joined by invite.
fn joined_community(b: &mut MockBackend) -> Workspace {
    let like = make(b, "Mine", WorkspaceKind::Community);
    let theirs = Workspace {
        id: foreign_id(7),
        name: "Garden".into(),
        owner_id: person_id("mei"),
        member_count: 4,
        default_channel: None,
        ..like
    };
    b.add_invite_to(
        theirs.clone(),
        Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: theirs.id,
            created_by: theirs.owner_id,
            created_by_name: "Mei Chen".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 0,
            revoked: false,
        },
    );
    let Ok(Reply::Directory(DirectoryReply::Joined(w))) = ask(
        b,
        DirectoryCommand::AcceptInvite {
            code: "8XK2PQ7M4D9R".into(),
        },
        Moment::ZERO,
    ) else {
        panic!("joined")
    };
    w
}

#[test]
fn a_channel_s_list_starts_from_its_making_and_takes_changes_and_mutes() {
    let mut b = MockBackend::connected();
    let w = mine(&mut b, WorkspaceKind::Team, 2);
    let mei = person_id("mei");
    let general = w.default_channel.clone().expect("#general").id;
    let Ok(AccessReply::ChannelAccess(list)) = access(
        &mut b,
        AccessCommand::FetchChannelAccess { channel: general },
    ) else {
        panic!("its list")
    };
    let base = roles_of(&mut b, w.id).base().expect("a base role").id;
    assert_eq!(list.entries.len(), 1);
    assert_eq!(
        list.entry(Subject::Role(base)).map(|e| e.level),
        Some(AccessLevel::Post)
    );
    assert!(!list.is_private);

    // A private channel: its maker manages it, its first people post.
    let mut private = with(w.id, "plans", ChannelKind::Text, true, "");
    if let Command::Conversation(ConversationCommand::CreateChannel { members, .. }) = &mut private
    {
        members.push(mei);
    }
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(plans))) =
        ask(&mut b, private, Moment::ZERO)
    else {
        panic!("made")
    };
    assert_eq!((plans.is_private, plans.member_count), (true, 2));
    let Ok(Reply::Conversation(ConversationReply::Details(details))) = ask(
        &mut b,
        ConversationCommand::FetchChannelDetails { channel: plans.id },
        Moment::ZERO,
    ) else {
        panic!("its details")
    };
    let ChannelDetails { members, .. } = *details;
    assert_eq!(members, [ME_ID, mei]);

    // Everyone may see it now: it is public.
    let Ok(AccessReply::ChannelAccessChanged(change)) = access(
        &mut b,
        AccessCommand::SetChannelAccess {
            channel: plans.id,
            to: Subject::Role(base),
            level: AccessLevel::See,
            until_ms: None,
        },
    ) else {
        panic!("set")
    };
    assert_eq!((change.is_private, change.member_count), (false, 2));
    assert!(told(
        &mut b,
        AccessCommand::RemoveChannelAccess {
            channel: plans.id,
            from: Subject::Role(base),
        },
        w.id
    ));

    let mute = |person| AccessCommand::MuteMember {
        channel: general,
        person,
        duration: MuteFor::Hour,
        reason: " spam ".into(),
    };
    let Ok(AccessReply::Mute(muted)) = access(&mut b, mute(mei)) else {
        panic!("muted")
    };
    assert_eq!(muted.until_ms, Some(MOCK_EPOCH_MS + 3_600_000));
    assert_eq!(muted.reason, "spam");
    assert_eq!(
        access(&mut b, mute(ME_ID)),
        no(ErrorCode::Forbidden, channel_access::MUTE_ABOVE)
    );
    let Ok(AccessReply::ChannelAccess(list)) = access(
        &mut b,
        AccessCommand::FetchChannelAccess { channel: general },
    ) else {
        panic!("its list")
    };
    assert_eq!(list.mutes, [muted]);
    assert_eq!(
        access(
            &mut b,
            AccessCommand::FetchChannelAccess {
                channel: foreign_id(4)
            }
        ),
        no(
            ErrorCode::NotFound,
            kizuna_contract_conversation::joining::NO_SUCH_CHANNEL
        )
    );
}

#[test]
fn bans_timeouts_and_automod_follow_the_server() {
    let mut b = MockBackend::connected();
    let w = mine(&mut b, WorkspaceKind::Community, 3);
    let mei = person_id("mei");
    let Ok(AccessReply::Ban(ban)) = access(
        &mut b,
        AccessCommand::BanMember {
            workspace: w.id,
            person: mei,
            reason: "spam".into(),
            delete_messages: DeleteWindow::None,
        },
    ) else {
        panic!("banned")
    };
    assert_eq!(
        (ban.banned_by, ban.banned_at_ms),
        (Some(ME_ID), MOCK_EPOCH_MS)
    );
    assert_eq!(
        access(
            &mut b,
            AccessCommand::BanMember {
                workspace: w.id,
                person: ME_ID,
                reason: String::new(),
                delete_messages: DeleteWindow::None,
            }
        ),
        no(ErrorCode::Forbidden, moderation::SANCTION_ABOVE)
    );
    let priya = person_id("priya");
    let Ok(AccessReply::Timeout(timeout)) = access(
        &mut b,
        AccessCommand::TimeoutMember {
            workspace: w.id,
            person: priya,
            duration: TimeoutFor::Hour,
            reason: String::new(),
        },
    ) else {
        panic!("timed out")
    };
    let Ok(AccessReply::Bans(bans)) =
        access(&mut b, AccessCommand::FetchBans(BansQuery::first(w.id)))
    else {
        panic!("the bans")
    };
    assert_eq!((bans.total, bans.more), (1, false));
    assert_eq!(
        bans.bans.first().map(|b| b.username.as_str()),
        Some("mei.chen")
    );
    assert_eq!(bans.timeouts, [timeout]);
    let Ok(AccessReply::Ban(lifted)) = access(
        &mut b,
        AccessCommand::UnbanMember {
            workspace: w.id,
            person: mei,
        },
    ) else {
        panic!("lifted")
    };
    assert_eq!(lifted.lifted_at_ms, Some(MOCK_EPOCH_MS));

    let Ok(AccessReply::Automod(rules)) =
        access(&mut b, AccessCommand::FetchAutomodRules { workspace: w.id })
    else {
        panic!("the rules")
    };
    assert!(rules.block_links_from_new_members);
    let mut change = AutomodChange::of(w.id);
    change.new_member_minutes = Some(0);
    assert_eq!(
        access(&mut b, AccessCommand::UpdateAutomod(change.clone())),
        no(ErrorCode::Invalid, moderation::BAD_NEW_MEMBER_MINUTES)
    );
    change.new_member_minutes = Some(30);
    let Ok(AccessReply::Automod(rules)) = access(&mut b, AccessCommand::UpdateAutomod(change))
    else {
        panic!("changed")
    };
    assert_eq!(rules.new_member_minutes, 30);
}

#[test]
fn a_joined_community_waits_for_its_rules_to_be_agreed() {
    let mut b = MockBackend::connected();
    let w = joined_community(&mut b);
    let Ok(AccessReply::Permissions(p)) = access(
        &mut b,
        AccessCommand::FetchEffectivePermissions { workspace: w.id },
    ) else {
        panic!("the permissions")
    };
    assert!(!p.owner);
    assert_eq!(p.capabilities, ["manage_invites"]);
    let general = fetch(&mut b, w.id)
        .channels
        .iter()
        .find(|c| c.name == "general")
        .expect("#general")
        .id;
    assert_eq!(
        p.may_in(general, "post").why_not(),
        Some(Because::RulesNotAgreed.explain())
    );
    let Ok(AccessReply::Screening(s)) = access(
        &mut b,
        AccessCommand::FetchRulesScreening { workspace: w.id },
    ) else {
        panic!("its screening")
    };
    assert!(s.enabled && s.awaiting && s.rules_channel.is_some());
    assert_eq!(
        access(
            &mut b,
            AccessCommand::UpdateRulesScreening(ScreeningChange::of(w.id))
        ),
        no(ErrorCode::Forbidden, screening::NO_SCREENING)
    );
    assert!(told(
        &mut b,
        AccessCommand::AgreeToRules { workspace: w.id },
        w.id
    ));
    let Ok(AccessReply::Permissions(p)) = access(
        &mut b,
        AccessCommand::FetchEffectivePermissions { workspace: w.id },
    ) else {
        panic!("the permissions")
    };
    assert!(p.may_in(general, "post").is_yes());
    assert!(!told(
        &mut b,
        AccessCommand::AgreeToRules { workspace: w.id },
        w.id
    ));
}
