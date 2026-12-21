//! Overview's details, listing, owner and Save (batch 5b), and the audit log's CSV.

use kizuna_client_core::backend::WorkspaceChange;
use kizuna_client_core::backend::directory::limits as rules;

use super::*;
use crate::admin::overview::Managers;
use crate::admin::overview_draft::{Field, OverviewDraft};
use crate::admin::words as w;

fn args() -> overview::OverviewArgs {
    overview::OverviewArgs {
        workspace: ws(),
        stats: Answer::Failed,
    }
}

/// Admin may manage the workspace; so may Bo, by name.
fn managing_roles(engine: &mut Engine, script: &Script) {
    let roles = Roles {
        workspace: ws(),
        roles: vec![role("Admin", 2, 3), role("Member", 0, 10)],
        grants: vec![
            grant("manage_workspace", "Admin"),
            WorkspaceGrant {
                workspace: ws(),
                capability: "manage_workspace".into(),
                to: Subject::Person(id("bo")),
                until_ms: None,
            },
            grant("ban_members", "Member"),
        ],
        my_position: i32::MAX,
    };
    answer(
        engine,
        script,
        Intent::Access(AccessIntent::FetchRoles { workspace: ws() }),
        Reply::Access(AccessReply::Roles(roles)),
    );
}

#[test]
fn the_owner_lists_the_community_and_hands_it_only_to_someone_who_can_manage_it() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    owner_permissions(&mut e, &s);
    managing_roles(&mut e, &s);
    let model = OverviewModel::build(&e, &args());
    let listing = model.listing.as_ref().expect("a community's listing");
    assert!(listing.public);
    assert!(listing.may.yes && listing.may_list.yes);
    assert_eq!(listing.categories[0].1, w::NOT_GIVEN);
    assert_eq!(
        listing.languages[0],
        (String::new(), w::NOT_GIVEN.to_owned())
    );
    assert!(model.may_transfer.yes);
    let m = &model.managers;
    assert!(m.includes(id("ada"), &[id("Admin")]), "an Admin may");
    assert!(m.includes(id("bo"), &[]), "granted by name");
    assert!(!m.includes(id("cy"), &[id("Member")]), "a member may not");
    assert!(
        !m.includes(id("owner"), &[id("Admin")]),
        "the owner isn't offered"
    );
}

#[test]
fn others_see_the_listing_and_the_transfer_disabled_in_the_contracts_words() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    permissions(&mut e, &s, &["manage_workspace"], 1);
    let model = OverviewModel::build(&e, &args());
    assert!(model.may_edit.yes);
    let listing = model.listing.expect("a community's listing");
    assert_eq!(listing.may.why, Some(rules::VISIBILITY_OWNER_ONLY));
    assert_eq!(listing.may_list.why, Some(rules::LISTING_OWNER_ONLY));
    assert_eq!(model.may_transfer.why, Some(rules::OWNER_ONLY));
    assert_eq!(
        model.managers,
        Managers {
            owner: Some(id("owner")),
            ..Managers::default()
        }
    );
}

#[test]
fn a_team_has_no_listing_and_never_sends_one() {
    let (mut e, s) = engine();
    let mut team = workspace("owner");
    team.kind = WorkspaceKind::Team;
    team.visibility = WorkspaceVisibility::Private;
    s.say(Event::Pushed(Push::WorkspaceCreated(team)));
    e.poll(now());
    let model = OverviewModel::build(&e, &args());
    assert!(model.listing.is_none());
    let mut draft = OverviewDraft::of(&model);
    draft.public = true;
    assert!(!draft.dirty(&model));
}

#[test]
fn save_sends_only_what_changed_and_nothing_when_nothing_did() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    load(
        &mut e,
        &s,
        list(
            vec![],
            vec![channel("general", None, 0), channel("random", None, 1)],
        ),
    );
    let model = OverviewModel::build(&e, &args());
    let mut draft = OverviewDraft::of(&model);
    assert!(!draft.dirty(&model), "as the workspace is");
    draft.name = "  Kizuna Core  ".into();
    assert!(
        !draft.dirty(&model),
        "spaces around the name aren't a change"
    );
    draft.name = "Kizuna".into();
    draft.description = "Line one\nLine two".into();
    draft.default_channel = Some(1);
    draft.icon_colour = Some(3);
    draft.public = false;
    draft.category = WorkspaceCategory::ALL[0];
    draft.language = "ja".into();
    let change = draft.change(&model);
    let mut want = WorkspaceChange::of(ws());
    want.name = Some("Kizuna".into());
    want.description = Some("Line one\nLine two".into());
    want.default_channel = Some(id("random"));
    want.icon_colour = Some(Some(3));
    want.visibility = Some(WorkspaceVisibility::Private);
    want.category = Some(WorkspaceCategory::ALL[0]);
    want.language = Some("ja".into());
    assert_eq!(change, want);
    // Back to the default colour clears it.
    let mut coloured = workspace("owner");
    coloured.about.icon_colour = Some(3);
    s.say(Event::Pushed(Push::WorkspaceUpdated(coloured)));
    e.poll(now());
    let model = OverviewModel::build(&e, &args());
    assert_eq!(model.icon_colour, Some(3));
    let mut draft = OverviewDraft::of(&model);
    draft.icon_colour = None;
    assert_eq!(draft.change(&model).icon_colour, Some(None));
}

#[test]
fn an_empty_name_is_said_under_the_name_in_the_samples_words() {
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    let model = OverviewModel::build(&e, &args());
    let mut draft = OverviewDraft::of(&model);
    assert_eq!(draft.problem(&model), None);
    draft.name = "   ".into();
    assert_eq!(draft.problem(&model), Some((Field::Name, w::NAME_EMPTY)));
    draft.name = "Kizuna".into();
    draft.description = "x".repeat(10_000);
    assert!(matches!(
        draft.problem(&model),
        Some((Field::Description, _))
    ));
}

#[test]
fn the_audit_csv_has_every_entry_safe_for_a_spreadsheet() {
    use kizuna_client_core::backend::AuditReply;
    use kizuna_client_core::backend::audit::WorkspaceLogFilter;
    use kizuna_client_core::backend::audit::{AuditChange, AuditEntry, AuditPage, AuditTarget};
    let (mut e, s) = engine();
    joined(&mut e, &s, "owner");
    let (csv, n) = crate::admin::audit_csv::audit_csv(&e, ws());
    assert_eq!(n, 0, "no log yet: the header only");
    assert_eq!(
        csv,
        "\u{feff}Time (UTC),Who,Action,Target,Changes,Reason\r\n"
    );
    let mut entry = AuditEntry::new(id("e1"), 1_797_850_683_000, "role.updated");
    entry.target = Some(AuditTarget::Role(id("Moderator")));
    entry.target_label = "=Moderators".into();
    entry.changes = vec![AuditChange {
        field: "name".into(),
        before: "Mods".into(),
        after: "Moderators".into(),
    }];
    entry.reason = "tidy, at last".into();
    let filter = WorkspaceLogFilter::all(ws());
    answer(
        &mut e,
        &s,
        Intent::Compliance(kizuna_client_engine::ComplianceIntent::FetchAuditLog { filter }),
        Reply::Audit(AuditReply::Events(AuditPage {
            entries: vec![entry],
            more: false,
            total: 1,
        })),
    );
    let (csv, n) = crate::admin::audit_csv::audit_csv(&e, ws());
    assert_eq!(n, 1);
    let row = csv.split("\r\n").nth(1).expect("a row");
    assert!(row.starts_with("2026-12-21T10:58:03Z,"), "{row}");
    assert!(
        row.contains(",'=Moderators,"),
        "a formula never runs: {row}"
    );
    assert!(row.contains("Mods → Moderators"), "{row}");
    assert!(row.ends_with(",\"tidy, at last\""), "{row}");
}
