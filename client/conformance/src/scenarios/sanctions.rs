//! Access's moderation commands (C20): bans, timeouts and automod's
//! rules. (Messaging's held messages are [`super::moderation`].)

use kizuna_client_core::backend::{
    AccessCommand, AccessReply, AutomodChange, AutomodRules, Ban, Bans, BansQuery, DeleteWindow,
    ErrorCode, PersonId, Timeout, TimeoutFor, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_access::moderation;
use kizuna_contract_directory as directory;

use super::{create, joined_theirs, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "ban_member",
        covers: &[moderation::BAN_MEMBER],
        run: ban_member,
    },
    Scenario {
        name: "unban_member",
        covers: &[moderation::UNBAN_MEMBER],
        run: unban_member,
    },
    Scenario {
        name: "timeout_member",
        covers: &[moderation::TIMEOUT_MEMBER],
        run: timeout_member,
    },
    Scenario {
        name: "end_timeout",
        covers: &[moderation::END_TIMEOUT],
        run: end_timeout,
    },
    Scenario {
        name: "fetch_bans",
        covers: &[moderation::FETCH_BANS],
        run: fetch_bans,
    },
    Scenario {
        name: "fetch_automod_rules",
        covers: &[moderation::FETCH_AUTOMOD_RULES],
        run: fetch_automod_rules,
    },
    Scenario {
        name: "update_automod",
        covers: &[moderation::UPDATE_AUTOMOD],
        run: update_automod,
    },
];

/// A reason one character too long.
fn too_long() -> String {
    "x".repeat(moderation::REASON_MAX + 1)
}

fn ban(workspace: WorkspaceId, person: PersonId, reason: &str) -> AccessCommand {
    AccessCommand::BanMember {
        workspace,
        person,
        reason: reason.into(),
        delete_messages: DeleteWindow::None,
    }
}

fn banned(w: &mut dyn World, command: AccessCommand) -> Result<Ban, Failure> {
    let got = w.me().access(command)?;
    Ok(want!(got, AccessReply::Ban(b) => b))
}

fn time_out(workspace: WorkspaceId, person: PersonId, reason: &str) -> AccessCommand {
    AccessCommand::TimeoutMember {
        workspace,
        person,
        duration: TimeoutFor::Hour,
        reason: reason.into(),
    }
}

fn timed(w: &mut dyn World, command: AccessCommand) -> Result<Timeout, Failure> {
    let got = w.me().access(command)?;
    Ok(want!(got, AccessReply::Timeout(t) => t))
}

/// A page of `query`'s bans, and the timeouts in force.
fn bans(w: &mut dyn World, query: BansQuery) -> Result<Bans, Failure> {
    let got = w.me().access(AccessCommand::FetchBans(query))?;
    Ok(want!(got, AccessReply::Bans(b) => b))
}

fn automod(w: &mut dyn World, workspace: WorkspaceId) -> Result<AutomodRules, Failure> {
    let got = w
        .me()
        .access(AccessCommand::FetchAutomodRules { workspace })?;
    Ok(want!(got, AccessReply::Automod(a) => a))
}

fn ban_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    // The reason first, then who may.
    w.me().refused(
        ban(team.id, them.id, &too_long()),
        ErrorCode::Invalid,
        moderation::REASON_TOO_LONG,
    )?;
    w.me().refused(
        ban(team.id, me, ""),
        ErrorCode::Forbidden,
        moderation::SANCTION_ABOVE,
    )?;
    let b = banned(w, ban(team.id, them.id, " Spam "))?;
    same!(
        (
            b.workspace,
            b.person,
            b.reason.as_str(),
            b.banned_by,
            b.lifted_at_ms,
            b.deleted_messages
        ),
        (team.id, them.id, "Spam", Some(me), None, 0),
        "banned, why kept"
    );
    ensure!(b.banned_at_ms > 0, "banned when? {b:?}");
    // Banned already: the same answer, nothing more done.
    let again = banned(w, ban(team.id, them.id, "Spam"))?;
    same!(
        (again.person, again.reason.as_str(), again.banned_by),
        (them.id, "Spam", Some(me)),
        "banned already"
    );
    same!(
        bans(w, BansQuery::first(team.id))?
            .bans
            .iter()
            .map(|b| b.person)
            .collect::<Vec<_>>(),
        vec![them.id],
        "listed once"
    );
    // In someone else's team: a member may not ban; an Admin may, but not
    // the owner.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let owner = ban(theirs.id, theirs.owner_id, "");
    w.me()
        .refused(owner.clone(), ErrorCode::Forbidden, moderation::NO_BAN)?;
    w.make_admin(theirs.id, me)?;
    w.me()
        .refused(owner, ErrorCode::Forbidden, moderation::SANCTION_ABOVE)
}

fn unban_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    banned(w, ban(team.id, them.id, "Spam"))?;
    let unban = || AccessCommand::UnbanMember {
        workspace: team.id,
        person: them.id,
    };
    let lifted = banned(w, unban())?;
    same!(
        (
            lifted.workspace,
            lifted.person,
            lifted.reason.as_str(),
            lifted.banned_by,
            lifted.lifted_at_ms.is_some()
        ),
        (team.id, them.id, "Spam", Some(me), true),
        "lifted"
    );
    let left = bans(w, BansQuery::first(team.id))?;
    same!((left.bans.len(), left.total), (0, 0), "no bans in force");
    // Not banned: the answer says only whom.
    let again = banned(w, unban())?;
    same!(
        (
            again.person,
            again.banned_by,
            again.banned_at_ms,
            again.lifted_at_ms
        ),
        (them.id, None, 0, None),
        "not banned"
    );
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::UnbanMember {
            workspace: theirs.id,
            person: theirs.owner_id,
        },
        ErrorCode::Forbidden,
        moderation::NO_BAN,
    )
}

fn timeout_member(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    w.me().refused(
        time_out(team.id, them.id, &too_long()),
        ErrorCode::Invalid,
        moderation::REASON_TOO_LONG,
    )?;
    w.me().refused(
        time_out(team.id, me, ""),
        ErrorCode::Forbidden,
        moderation::SANCTION_ABOVE,
    )?;
    let stranger = w.stranger()?;
    w.me().refused(
        time_out(team.id, stranger.id, ""),
        ErrorCode::Forbidden,
        directory::NOT_A_MEMBER,
    )?;
    let t = timed(w, time_out(team.id, them.id, " Cool off "))?;
    same!(
        (
            t.workspace,
            t.person,
            t.reason.as_str(),
            t.set_by,
            t.until_ms.is_some()
        ),
        (team.id, them.id, "Cool off", Some(me), true),
        "timed out for an hour"
    );
    let listed = bans(w, BansQuery::first(team.id))?;
    same!(
        listed
            .timeouts
            .iter()
            .map(|t| (t.person, t.reason.as_str(), t.until_ms.is_some()))
            .collect::<Vec<_>>(),
        vec![(them.id, "Cool off", true)],
        "in force, with the bans"
    );
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        time_out(theirs.id, theirs.owner_id, ""),
        ErrorCode::Forbidden,
        moderation::NO_TIMEOUT,
    )
}

fn end_timeout(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    timed(w, time_out(team.id, them.id, "Cool off"))?;
    let end = || AccessCommand::EndTimeout {
        workspace: team.id,
        person: them.id,
    };
    let ended = timed(w, end())?;
    same!(
        ended,
        Timeout {
            workspace: team.id,
            person: them.id,
            until_ms: None,
            reason: String::new(),
            set_by: Some(me),
        },
        "ended now"
    );
    same!(
        bans(w, BansQuery::first(team.id))?.timeouts,
        Vec::<Timeout>::new(),
        "none in force"
    );
    // None in force: the same answer.
    same!(timed(w, end())?, ended, "ended already");
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.make_admin(theirs.id, me)?;
    w.me().refused(
        AccessCommand::EndTimeout {
            workspace: theirs.id,
            person: theirs.owner_id,
        },
        ErrorCode::Forbidden,
        moderation::SANCTION_ABOVE,
    )
}

fn fetch_bans(w: &mut dyn World) -> Result<(), Failure> {
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let none = bans(w, BansQuery::first(team.id))?;
    same!(
        (
            none.workspace,
            none.bans.len(),
            none.more,
            none.total,
            none.timeouts.len()
        ),
        (team.id, 0, false, 0, 0),
        "nobody banned yet"
    );
    // Someone who isn't a member can be banned too (they can't join).
    let stranger = w.stranger()?;
    banned(w, ban(team.id, them.id, "First"))?;
    banned(w, ban(team.id, stranger.id, "Second"))?;
    let first = bans(
        w,
        BansQuery {
            workspace: team.id,
            before: None,
            limit: 1,
        },
    )?;
    same!(
        (
            first
                .bans
                .iter()
                .map(|b| (b.person, b.reason.as_str()))
                .collect::<Vec<_>>(),
            first.more,
            first.total
        ),
        (vec![(stranger.id, "Second")], true, 2),
        "the newest first"
    );
    let next = first
        .next(1)
        .ok_or_else(|| Failure::new(format!("no page after {first:?}")))?;
    let rest = bans(w, next)?;
    same!(
        (
            rest.bans
                .iter()
                .map(|b| (b.person, b.reason.as_str()))
                .collect::<Vec<_>>(),
            rest.more,
            rest.total
        ),
        (vec![(them.id, "First")], false, 2),
        "then the one before"
    );
    w.me().refused(
        AccessCommand::FetchBans(BansQuery {
            workspace: team.id,
            before: Some((0, them.id)),
            limit: 0,
        }),
        ErrorCode::Invalid,
        moderation::BAD_CURSOR,
    )?;
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::FetchBans(BansQuery::first(theirs.id)),
        ErrorCode::Forbidden,
        moderation::NO_BAN,
    )
}

fn fetch_automod_rules(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    same!(
        automod(w, team.id)?,
        AutomodRules {
            workspace: team.id,
            block_links_from_new_members: false,
            new_member_minutes: moderation::NEW_MEMBER_MINUTES_DEFAULT,
            word_filter_enabled: false,
            words: Vec::new(),
        },
        "a team's: nothing blocked or held"
    );
    let community = create(w, "Club", WorkspaceKind::Community)?;
    same!(
        automod(w, community.id)?.block_links_from_new_members,
        true,
        "a community keeps links from new members"
    );
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::FetchAutomodRules {
            workspace: theirs.id,
        },
        ErrorCode::Forbidden,
        moderation::NO_AUTOMOD,
    )
}

fn update_automod(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::UpdateAutomod(AutomodChange {
            words: Some(vec!["x".repeat(moderation::WORD_MAX + 1)]),
            ..AutomodChange::of(team.id)
        }),
        ErrorCode::Invalid,
        moderation::BAD_WORDS,
    )?;
    w.me().refused(
        AccessCommand::UpdateAutomod(AutomodChange {
            new_member_minutes: Some(0),
            ..AutomodChange::of(team.id)
        }),
        ErrorCode::Invalid,
        moderation::BAD_NEW_MEMBER_MINUTES,
    )?;
    let words = vec![" Darn ".to_owned(), "heck".to_owned()];
    let got = w.me().access(AccessCommand::UpdateAutomod(AutomodChange {
        word_filter_enabled: Some(true),
        words: Some(words.clone()),
        new_member_minutes: Some(30),
        ..AutomodChange::of(team.id)
    }))?;
    let set = want!(got, AccessReply::Automod(a) => a);
    same!(
        set,
        AutomodRules {
            workspace: team.id,
            block_links_from_new_members: false,
            new_member_minutes: 30,
            word_filter_enabled: true,
            words: moderation::checked_words(&words).map_err(Failure::new)?,
        },
        "what was set changed, the rest kept"
    );
    same!(automod(w, team.id)?, set, "kept");
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::UpdateAutomod(AutomodChange::of(theirs.id)),
        ErrorCode::Forbidden,
        moderation::NO_AUTOMOD,
    )
}
