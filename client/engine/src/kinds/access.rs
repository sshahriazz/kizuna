//! Access's kinds (C20): its six queries read only; the gateway keys none
//! of its eighteen changes, so none goes again by itself (it may have
//! landed).

use kizuna_client_core::backend::AccessCommand;

use crate::retry::Kind;

/// `command`'s kind.
pub(super) fn kind(command: &AccessCommand) -> Kind {
    match command {
        AccessCommand::FetchRoles { .. }
        | AccessCommand::FetchChannelAccess { .. }
        | AccessCommand::FetchBans(_)
        | AccessCommand::FetchAutomodRules { .. }
        | AccessCommand::FetchEffectivePermissions { .. }
        | AccessCommand::FetchRulesScreening { .. } => Kind::ReadOnly,
        AccessCommand::CreateRole(_)
        | AccessCommand::UpdateRole(_)
        | AccessCommand::ReorderRoles { .. }
        | AccessCommand::DeleteRole { .. }
        | AccessCommand::SetMemberRoles { .. }
        | AccessCommand::Grant(_)
        | AccessCommand::Revoke { .. }
        | AccessCommand::SetChannelAccess { .. }
        | AccessCommand::RemoveChannelAccess { .. }
        | AccessCommand::MuteMember { .. }
        | AccessCommand::UnmuteMember { .. }
        | AccessCommand::BanMember { .. }
        | AccessCommand::UnbanMember { .. }
        | AccessCommand::TimeoutMember { .. }
        | AccessCommand::EndTimeout { .. }
        | AccessCommand::UpdateAutomod(_)
        | AccessCommand::UpdateRulesScreening(_)
        | AccessCommand::AgreeToRules { .. } => Kind::NotRetried,
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{
        AccessLevel, AutomodChange, BansQuery, Command, DeleteWindow, Id, MuteFor, RoleChange,
        RoleDraft, ScreeningChange, Subject, TimeoutFor, WorkspaceGrant,
    };

    use crate::kinds::{kind, latest, sends_to};
    use crate::requests::access as requests;
    use crate::retry::Kind;

    #[test]
    fn access_queries_read_only_and_its_changes_never_go_again_by_themselves() {
        let (team, general, ada, role) = (
            Id::from_u128(1),
            Id::from_u128(2),
            Id::from_u128(3),
            Id::from_u128(4),
        );
        let draft = RoleDraft {
            workspace: team,
            name: "Helpers".into(),
            colour: None,
            mentionable: false,
            hoist: false,
        };
        let grant = WorkspaceGrant {
            workspace: team,
            capability: "kick_members".into(),
            to: Subject::Role(role),
            until_ms: None,
        };
        let rows: Vec<(Command, Kind)> = vec![
            (requests::fetch_roles(team), Kind::ReadOnly),
            (requests::fetch_channel_access(general), Kind::ReadOnly),
            (requests::fetch_bans(BansQuery::first(team)), Kind::ReadOnly),
            (requests::fetch_automod_rules(team), Kind::ReadOnly),
            (requests::fetch_permissions(team), Kind::ReadOnly),
            (requests::fetch_rules_screening(team), Kind::ReadOnly),
            (requests::create_role(draft), Kind::NotRetried),
            (
                requests::update_role(RoleChange::of(role)),
                Kind::NotRetried,
            ),
            (requests::reorder_roles(team, vec![role]), Kind::NotRetried),
            (requests::delete_role(role), Kind::NotRetried),
            (
                requests::set_member_roles(team, ada, Vec::new()),
                Kind::NotRetried,
            ),
            (requests::grant(grant), Kind::NotRetried),
            (
                requests::revoke(team, "kick_members".into(), Subject::Role(role)),
                Kind::NotRetried,
            ),
            (
                requests::set_channel_access(general, Subject::Person(ada), AccessLevel::See, None),
                Kind::NotRetried,
            ),
            (
                requests::remove_channel_access(general, Subject::Person(ada)),
                Kind::NotRetried,
            ),
            (
                requests::mute_member(general, ada, MuteFor::Hour, String::new()),
                Kind::NotRetried,
            ),
            (requests::unmute_member(general, ada), Kind::NotRetried),
            (
                requests::ban_member(team, ada, String::new(), DeleteWindow::None),
                Kind::NotRetried,
            ),
            (requests::unban_member(team, ada), Kind::NotRetried),
            (
                requests::timeout_member(team, ada, TimeoutFor::Hour, String::new()),
                Kind::NotRetried,
            ),
            (requests::end_timeout(team, ada), Kind::NotRetried),
            (
                requests::update_automod(AutomodChange::of(team)),
                Kind::NotRetried,
            ),
            (
                requests::update_rules_screening(ScreeningChange::of(team)),
                Kind::NotRetried,
            ),
            (requests::agree_to_rules(team), Kind::NotRetried),
        ];
        assert_eq!(rows.len(), 24, "every access command");
        for (command, want) in rows {
            assert_eq!(kind(&command), want, "{command:?}");
            assert_eq!(latest(&command), None, "{command:?}");
            assert_eq!(sends_to(&command), None, "{command:?}");
        }
    }
}
