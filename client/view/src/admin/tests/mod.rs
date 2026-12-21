//! Workspace settings' and Discover's models (S18): plain Rust on a scripted engine.

use std::sync::Arc;

use kizuna_client_core::backend::access::limits::{
    NO_ROLE_OF_YOUR_OWN, NOT_YOURS_TO_SHARE, PERSON_ABOVE, ROLE_ABOVE,
};
use kizuna_client_core::backend::directory::limits::OWNER_NOT_KICKED;
use kizuna_client_core::backend::{
    AccessLevel, AccessReply, AutomodRules, Ban, Bans, ChannelAccess, ChannelAccessEntry,
    ChannelMute, ChannelRef, DirectoryReply, DiscoverListing, EffectivePermissions, Event, Member,
    MemberPage, Push, Reply, Role, Roles, Subject, Timeout, Workspace, WorkspaceAbout,
    WorkspaceCategory, WorkspaceGrant, WorkspaceKind, WorkspaceStats, WorkspaceVisibility,
};
use kizuna_client_engine::{AccessIntent, Engine, Intent, Outcome};

use super::*;
use crate::channel::Calendar;
use crate::people::MemberPages;
use crate::tests::{Script, channel, engine, id, list, load, now, ws};
use crate::{Memo, Refresh, ViewModel};

const MIN: i64 = 60_000;

fn workspace(owner: &str) -> Workspace {
    Workspace {
        id: ws(),
        slug: "team".into(),
        name: "Kizuna Core".into(),
        kind: WorkspaceKind::Community,
        owner_id: id(owner),
        default_channel: Some(ChannelRef {
            id: id("general"),
            name: "general".into(),
        }),
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Public,
        about: WorkspaceAbout {
            description: "Where we build Kizuna.".into(),
            ..WorkspaceAbout::default()
        },
    }
}

fn joined(engine: &mut Engine, script: &Script, owner: &str) {
    script.say(Event::Pushed(Push::WorkspaceCreated(workspace(owner))));
    engine.poll(now());
}

/// Sends `intent` and answers it with `reply`.
fn answer(engine: &mut Engine, script: &Script, intent: Intent, reply: Reply) {
    let Outcome::Sent(id) = engine.handle(intent, now()) else {
        panic!("sent")
    };
    engine.poll(now());
    script.say(Event::Reply(id, Ok(reply)));
    engine.poll(now());
}

/// The Moderator role's colour; the others have none.
const MODERATOR_COLOUR: u32 = 0x003b_82f6;

fn role(name: &str, position: i32, members: u32) -> Role {
    Role {
        id: id(name),
        workspace: ws(),
        name: name.into(),
        colour: (name == "Moderator").then_some(MODERATOR_COLOUR),
        position,
        is_base: position == 0,
        hoist: false,
        mentionable: name == "Admin",
        member_count: members,
    }
}

fn grant(capability: &str, to: &str) -> WorkspaceGrant {
    WorkspaceGrant {
        workspace: ws(),
        capability: capability.into(),
        to: Subject::Role(id(to)),
        until_ms: None,
    }
}

/// Admin (3), Moderator (2), Member (every one); you stand at `mine`.
fn roles(engine: &mut Engine, script: &Script, mine: i32) {
    let roles = Roles {
        workspace: ws(),
        roles: vec![
            role("Admin", 2, 3),
            role("Moderator", 1, 2),
            role("Member", 0, 1_284),
        ],
        grants: vec![
            grant("manage_roles", "Admin"),
            grant("ban_members", "Moderator"),
        ],
        my_position: mine,
    };
    answer(
        engine,
        script,
        Intent::Access(AccessIntent::FetchRoles { workspace: ws() }),
        Reply::Access(AccessReply::Roles(roles)),
    );
}

/// You own the workspace.
fn owner_permissions(engine: &mut Engine, script: &Script) {
    answer(
        engine,
        script,
        Intent::Access(AccessIntent::FetchPermissions { workspace: ws() }),
        Reply::Access(AccessReply::Permissions(EffectivePermissions {
            workspace: ws(),
            owner: true,
            my_position: i32::MAX,
            capabilities: Vec::new(),
            denied: Vec::new(),
            channels: Vec::new(),
        })),
    );
}

fn permissions(engine: &mut Engine, script: &Script, capabilities: &[&str], mine: i32) {
    answer(
        engine,
        script,
        Intent::Access(AccessIntent::FetchPermissions { workspace: ws() }),
        Reply::Access(AccessReply::Permissions(EffectivePermissions {
            workspace: ws(),
            owner: false,
            my_position: mine,
            capabilities: capabilities.iter().map(|c| (*c).to_owned()).collect(),
            denied: Vec::new(),
            channels: Vec::new(),
        })),
    );
}

#[test]
fn numbers_and_words() {
    assert_eq!(words::number(0), "0");
    assert_eq!(words::number(999), "999");
    assert_eq!(words::number(18_406), "18,406");
    assert_eq!(words::number(1_234_567), "1,234,567");
    assert_eq!(words::members_count(1), "1 member");
    assert_eq!(words::members_count(1_284), "1,284 members");
    assert_eq!(
        words::links_about(10),
        "People who joined in the last 10 minutes can't post links."
    );
    assert_eq!(
        words::links_about(60),
        "People who joined in the last hour can't post links."
    );
    assert_eq!(moderation::slowmode_label(0), "Off");
    assert_eq!(moderation::slowmode_label(30), "30 s");
    assert_eq!(moderation::slowmode_label(900), "15 min");
    assert_eq!(moderation::slowmode_label(3_600), "1 h");
    assert_eq!(audit::field_words("default_channel"), "Default channel");
    assert_eq!(audit::action_words("role.updated"), "Updated role");
    assert_eq!(audit::action_words("role.new_thing"), "role.new_thing");
}

#[test]
fn every_capability_and_action_has_words() {
    use kizuna_client_core::backend::access::CAPABILITIES;
    use kizuna_client_core::backend::audit::limits::WORKSPACE_ACTIONS;
    for c in CAPABILITIES {
        assert_ne!(roles::capability_label(c), words::UNKNOWN_CAPABILITY, "{c}");
    }
    for (a, _) in WORKSPACE_ACTIONS {
        assert!(words::ACTION_WORDS.iter().any(|(w, _)| *w == a), "{a}");
    }
}

#[test]
fn the_side_navigation_lists_every_page_once_in_its_groups() {
    let listed: Vec<Page> = GROUPS.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    assert_eq!(listed, Page::ALL);
    assert_eq!(Page::Roles.title(), "Roles");
    assert!(Page::Overview.soon().is_none());
    assert!(Page::Retention.soon().is_some());
    assert!(Page::Agents.soon().is_some());
}

#[test]
fn the_overview_shows_the_numbers_once_they_come_and_members_by_role() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    load(
        &mut e,
        &s,
        list(
            vec![],
            vec![channel("general", None, 0), channel("random", None, 1)],
        ),
    );
    let mut args = overview::OverviewArgs {
        workspace: ws(),
        stats: Answer::Waiting,
    };
    let mut memo = Memo::<OverviewModel>::new(&e, args.clone());
    let model = memo.model();
    assert_eq!(model.stats, Loading::Loading);
    assert_eq!(model.tiles[0].a11y_label, "Members: —");
    assert_eq!(model.chart, Loading::Loading);
    assert_eq!(model.kind_line, "Community · Public");
    assert_eq!(model.default_channel, Some(0));
    assert_eq!(model.channels[1].label, "#random");
    args.stats = Answer::Got(WorkspaceStats {
        workspace: ws(),
        messages_this_week: 18_406,
        channel_count: 9,
        member_count: 1_284,
        as_of_ms: 1,
    });
    assert_eq!(memo.refresh(&e, &args), Refresh::Changed);
    let tiles: Vec<&str> = memo
        .model()
        .tiles
        .iter()
        .map(|t| t.a11y_label.as_str())
        .collect();
    assert_eq!(
        tiles,
        [
            "Members: 1,284",
            "Channels: 9",
            "Messages this week: 18,406"
        ]
    );
    roles(&mut e, &s, 2);
    memo.refresh(&e, &args);
    let bars: Vec<(&str, &str)> = memo
        .model()
        .members_by_role
        .iter()
        .map(|b| (b.label.as_str(), b.value_text.as_str()))
        .collect();
    assert_eq!(
        bars,
        [("Admin", "3"), ("Moderator", "2"), ("Member", "1,284")]
    );
    assert_eq!(memo.model().chart, Loading::Ready);
}

#[test]
fn the_overview_is_read_only_without_manage_workspace() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    let args = overview::OverviewArgs {
        workspace: ws(),
        stats: Answer::Failed,
    };
    permissions(&mut e, &s, &[], 1);
    let model = OverviewModel::build(&e, &args);
    assert!(!model.may_edit.yes);
    assert!(model.may_edit.why.is_some());
    assert_eq!(model.stats, Loading::Failed);
    permissions(&mut e, &s, &["manage_workspace"], 1);
    assert!(OverviewModel::build(&e, &args).may_edit.yes);
}

#[test]
fn roles_at_or_above_yours_are_locked_and_the_matrix_reads_the_grants() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    permissions(&mut e, &s, &["manage_roles"], 2);
    roles(&mut e, &s, 2);
    let args = roles::RolesArgs {
        workspace: ws(),
        selected: None,
    };
    let model = RolesModel::build(&e, &args);
    assert_eq!(model.state, Loading::Ready);
    let rows: Vec<(&str, bool)> = model
        .rows
        .iter()
        .map(|r| (r.a11y_label.as_str(), r.locked))
        .collect();
    assert_eq!(
        rows,
        [
            ("Admin, 3 members", true),
            ("Moderator, 2 members", false),
            ("Member, 1,284 members", false),
        ]
    );
    let editor = model.editor.as_ref().unwrap();
    assert_eq!(editor.heading, "Edit Admin");
    assert_eq!(editor.may.why, Some(ROLE_ABOVE));
    assert!(!editor.move_down);
    // Who can do what: Manage roles for Admin, Ban members for Moderator.
    let m = &model.matrix;
    assert_eq!(m.capabilities.len(), 14);
    assert_eq!(m.capabilities[1], ("manage_roles", "Manage roles"));
    assert!(m.is_granted(1, 0) && !m.is_granted(1, 1));
    assert!(m.is_granted(8, 1));
    assert!(m.columns[0].locked && !m.columns[1].locked);
    // Each role's colour goes with it, to its hierarchy row and its column's header.
    let colours: Vec<Option<u32>> = model.rows.iter().map(|r| r.colour).collect();
    assert_eq!(colours, [None, Some(MODERATOR_COLOUR), None]);
    assert_eq!(m.columns[1].colour, Some(MODERATOR_COLOUR));
    // Only what you hold yourself can be shared: Manage roles, not Ban members.
    assert!(!m.is_locked(1, 1) && m.is_locked(8, 1) && m.is_locked(1, 0));
    assert_eq!(m.row_why(8), Some(NOT_YOURS_TO_SHARE));
    assert_eq!(m.row_why(1), None);
    assert!(model.create.yes);
    // Moderator can't move above Admin (locked); it can't move below the base role either.
    assert_eq!(model.moved(id("Moderator"), true), None);
    assert_eq!(model.moved(id("Moderator"), false), None);
    assert_eq!(
        model.dragged(1, 0),
        None,
        "not across a role at or above yours"
    );
    let moderator = RolesModel::build(
        &e,
        &roles::RolesArgs {
            selected: Some(id("Moderator")),
            ..args
        },
    );
    let editor = moderator.editor.unwrap();
    assert!(editor.may.yes);
    assert!(!editor.move_up && !editor.move_down);
    assert_eq!(editor.mention_line, words::MENTION_OFF);
}

#[test]
fn the_owner_may_change_every_role_and_reorder_them() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "me");
    owner_permissions(&mut e, &s);
    roles(&mut e, &s, 2);
    let model = RolesModel::build(
        &e,
        &roles::RolesArgs {
            workspace: ws(),
            selected: Some(id("Moderator")),
        },
    );
    assert!(model.rows.iter().all(|r| !r.locked));
    let m = &model.matrix;
    assert!((0..m.capabilities.len()).all(|c| (0..m.columns.len()).all(|r| !m.is_locked(c, r))));
    assert_eq!(
        model.moved(id("Moderator"), true),
        Some(vec![id("Moderator"), id("Admin")])
    );
    assert!(model.editor.as_ref().unwrap().move_up);
    // Dragged: Moderator to the top, Admin below it; never onto or past the base role.
    assert_eq!(
        model.dragged(1, 0),
        Some(vec![id("Moderator"), id("Admin")])
    );
    assert_eq!(
        model.dragged(0, 1),
        Some(vec![id("Moderator"), id("Admin")])
    );
    assert_eq!(model.dragged(1, 1), None);
    assert_eq!(model.dragged(1, 2), None, "the base role keeps its place");
    assert_eq!(model.dragged(2, 0), None, "the base role can't be dragged");
}

#[test]
fn making_a_role_needs_a_role_of_your_own() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    permissions(&mut e, &s, &["manage_roles"], 0);
    roles(&mut e, &s, 0);
    let args = roles::RolesArgs {
        workspace: ws(),
        selected: None,
    };
    let model = RolesModel::build(&e, &args);
    assert_eq!(model.create.why, Some(NO_ROLE_OF_YOUR_OWN));
}

mod ends;
mod more;
mod overview_more;
