//! Discover (C19, slice 4.8): listed communities, a preview, joining
//! without an invite, and hiding one.

use kizuna_contract_directory::discover;

use super::super::discover::LISTED_AFTER_MS;
use super::*;
use crate::backend::{
    DiscoverQuery, WorkspaceAbout, WorkspaceCategory, WorkspaceChange, WorkspaceVisibility,
};
use crate::mock::person_id;

fn directory(result: Result<Reply, BackendError>) -> DirectoryReply {
    match result {
        Ok(Reply::Directory(reply)) => reply,
        other => panic!("a directory answer, got {other:?}"),
    }
}

fn search(query: &str) -> DirectoryCommand {
    DirectoryCommand::DiscoverWorkspaces(DiscoverQuery {
        query: query.into(),
        ..DiscoverQuery::default()
    })
}

/// The names Discover lists for `query` at `t`, and how many match in
/// all.
fn listed_at(b: &mut MockBackend, query: &str, t: Moment) -> (Vec<String>, u32) {
    let DirectoryReply::Discovered { listings, total } = directory(ask(b, search(query), t)) else {
        panic!("discovered")
    };
    (listings.into_iter().map(|l| l.name).collect(), total)
}

/// [`listed_at`] at the mock's first moment.
fn listed(b: &mut MockBackend, query: &str) -> (Vec<String>, u32) {
    listed_at(b, query, Moment::ZERO)
}

/// A day (and a moment) on: old enough to be listed.
fn a_day_on() -> Moment {
    Moment::ZERO + Duration::from_millis(LISTED_AFTER_MS.unsigned_abs() + 1)
}

#[test]
fn communities_are_listed_previewed_and_joined_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected().with_wall_clock(500);
    let DirectoryReply::WorkspaceCreated(club) = directory(ask(
        &mut b,
        DirectoryCommand::CreateWorkspace {
            name: "Book club".into(),
            kind: WorkspaceKind::Community,
        },
        t,
    )) else {
        panic!("made")
    };
    // As the server lists them (C32): a public community with a
    // description, a day old.
    assert_eq!(listed(&mut b, ""), (Vec::new(), 0), "not described");
    let mut describe = WorkspaceChange::of(club.id);
    describe.description = Some("We read.".into());
    directory(ask(&mut b, DirectoryCommand::UpdateWorkspace(describe), t));
    assert_eq!(listed(&mut b, ""), (Vec::new(), 0), "not a day old");
    let t = a_day_on();
    assert_eq!(listed_at(&mut b, "", t), (vec!["Book club".to_owned()], 1));
    let listed = |b: &mut MockBackend, query: &str| listed_at(b, query, t);
    // Private, it isn't.
    let visible = |b: &mut MockBackend, visibility| {
        let mut change = WorkspaceChange::of(club.id);
        change.visibility = Some(visibility);
        directory(ask(b, DirectoryCommand::UpdateWorkspace(change), t));
    };
    visible(&mut b, WorkspaceVisibility::Private);
    assert_eq!(listed(&mut b, ""), (Vec::new(), 0));
    visible(&mut b, WorkspaceVisibility::Public);
    let garden = Workspace {
        id: foreign_id(1),
        name: "Garden".into(),
        owner_id: person_id("mei"),
        member_count: 40,
        visibility: WorkspaceVisibility::Public,
        about: WorkspaceAbout {
            description: "Plants and seeds.".into(),
            category: WorkspaceCategory::Science,
            ..WorkspaceAbout::default()
        },
        ..club.clone()
    };
    b.list_community(garden.clone());
    // Most members first; by name or description; by category.
    assert_eq!(
        listed(&mut b, ""),
        (vec!["Garden".to_owned(), "Book club".to_owned()], 2)
    );
    assert_eq!(listed(&mut b, "seed"), (vec!["Garden".to_owned()], 1));
    let DirectoryReply::Discovered { listings, .. } = directory(ask(
        &mut b,
        DirectoryCommand::DiscoverWorkspaces(DiscoverQuery {
            category: WorkspaceCategory::Science,
            ..DiscoverQuery::default()
        }),
        t,
    )) else {
        panic!("discovered")
    };
    assert_eq!(
        listings
            .iter()
            .map(|l| (l.id, l.joined))
            .collect::<Vec<_>>(),
        [(garden.id, false)]
    );
    assert_eq!(
        ask(
            &mut b,
            search(&"x".repeat(discover::DISCOVER_QUERY_MAX + 1)),
            t
        ),
        refused(ErrorCode::Invalid, discover::QUERY_TOO_LONG)
    );

    // A preview: the card, and the names of the channels everyone sees
    // (not #moderators), in sidebar order; listed ones screen newcomers.
    let DirectoryReply::Preview(preview) = directory(ask(
        &mut b,
        DirectoryCommand::PreviewWorkspace {
            workspace: garden.id,
        },
        t,
    )) else {
        panic!("a preview")
    };
    assert_eq!(preview.listing.description, "Plants and seeds.");
    assert_eq!(preview.channel_names, ["rules", "announcements", "general"]);
    assert!(preview.rules_screening);
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::PreviewWorkspace {
                workspace: foreign_id(2)
            },
            t
        ),
        refused(ErrorCode::NotFound, discover::NOT_LISTED)
    );

    // Joining: in, counted, and listed as joined; again is fine.
    let join = DirectoryCommand::JoinWorkspace {
        workspace: garden.id,
    };
    let DirectoryReply::Joined(w) = directory(ask(&mut b, join.clone(), t)) else {
        panic!("joined")
    };
    let day = i64::try_from(t.as_millis()).unwrap_or(i64::MAX);
    assert_eq!((w.member_count, w.joined_at_ms), (41, 500 + day));
    assert!(matches!(
        directory(ask(&mut b, join, t)),
        DirectoryReply::Joined(again) if again.id == garden.id
    ));
    let DirectoryReply::Discovered { listings, .. } = directory(ask(&mut b, search("garden"), t))
    else {
        panic!("discovered")
    };
    assert!(listings.iter().all(|l| l.joined));
}

#[test]
fn a_server_admin_hides_communities_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected().with_wall_clock(900);
    let DirectoryReply::WorkspaceCreated(team) = directory(ask(
        &mut b,
        DirectoryCommand::CreateWorkspace {
            name: "Book club".into(),
            kind: WorkspaceKind::Team,
        },
        t,
    )) else {
        panic!("made")
    };
    let garden = Workspace {
        id: foreign_id(1),
        name: "Garden".into(),
        kind: WorkspaceKind::Community,
        owner_id: person_id("mei"),
        visibility: WorkspaceVisibility::Public,
        created_at_ms: 900 - LISTED_AFTER_MS,
        about: WorkspaceAbout {
            description: "Plants and seeds.".into(),
            ..WorkspaceAbout::default()
        },
        ..team.clone()
    };
    b.list_community(garden.clone());
    let hide = |hidden| DirectoryCommand::SetDiscoverHidden {
        workspace: garden.id,
        hidden,
    };
    assert_eq!(
        directory(ask(&mut b, hide(true), t)),
        DirectoryReply::DiscoverHidden {
            workspace: garden.id,
            hidden: true
        }
    );
    assert_eq!(listed(&mut b, ""), (Vec::new(), 0));
    let DirectoryReply::Hidden { listings, more } = directory(ask(
        &mut b,
        DirectoryCommand::FetchDiscoverHidden {
            before: None,
            limit: 0,
        },
        t,
    )) else {
        panic!("hidden")
    };
    assert!(!more);
    assert_eq!(
        listings
            .iter()
            .map(|h| (h.listing.id, h.hidden_at_ms))
            .collect::<Vec<_>>(),
        [(garden.id, 900)]
    );
    // After the last page's last: nothing more.
    let DirectoryReply::Hidden { listings, .. } = directory(ask(
        &mut b,
        DirectoryCommand::FetchDiscoverHidden {
            before: Some((900, garden.id)),
            limit: 0,
        },
        t,
    )) else {
        panic!("hidden")
    };
    assert!(listings.is_empty());
    // Listed again; an unknown community isn't listed.
    directory(ask(&mut b, hide(false), t));
    assert_eq!(listed(&mut b, ""), (vec!["Garden".to_owned()], 1));
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::SetDiscoverHidden {
                workspace: foreign_id(5),
                hidden: true
            },
            t
        ),
        refused(ErrorCode::NotFound, discover::NOT_LISTED)
    );
    // A team is never on Discover; a private community may be hidden
    // (C32: as the server).
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::SetDiscoverHidden {
                workspace: team.id,
                hidden: true
            },
            t
        ),
        refused(ErrorCode::NotFound, discover::NOT_LISTED)
    );
    let DirectoryReply::WorkspaceCreated(club) = directory(ask(
        &mut b,
        DirectoryCommand::CreateWorkspace {
            name: "Club".into(),
            kind: WorkspaceKind::Community,
        },
        t,
    )) else {
        panic!("made")
    };
    let mut private = WorkspaceChange::of(club.id);
    private.visibility = Some(WorkspaceVisibility::Private);
    directory(ask(&mut b, DirectoryCommand::UpdateWorkspace(private), t));
    assert_eq!(
        directory(ask(
            &mut b,
            DirectoryCommand::SetDiscoverHidden {
                workspace: club.id,
                hidden: true
            },
            t
        )),
        DirectoryReply::DiscoverHidden {
            workspace: club.id,
            hidden: true
        }
    );
}
