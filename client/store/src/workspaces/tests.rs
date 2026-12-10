//! The workspaces store's tests.

use kizuna_client_core::backend::{
    ApiError, ChannelRef, ErrorCode, WorkspaceKind, WorkspaceVisibility,
};

use super::*;
use crate::test_id as id;

fn ws(handle: &str, name: &str) -> Workspace {
    Workspace {
        id: id(handle),
        slug: name.to_lowercase(),
        name: name.into(),
        kind: WorkspaceKind::Team,
        owner_id: id("me"),
        default_channel: Some(ChannelRef {
            id: id(&format!("{handle}-general")),
            name: "general".into(),
        }),
        member_count: 1,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: kizuna_client_core::backend::WorkspaceAbout::default(),
    }
}

const ADMIN: WorkspacePolicy = WorkspacePolicy {
    admins_only: true,
    may_create: true,
};

#[test]
fn the_list_is_the_server_s_and_each_workspace_appears_once() {
    let mut w = Workspaces::default();
    assert!(!w.loaded() && w.policy().is_none(), "nothing assumed");
    w.asked(1);
    assert!(w.fetching());
    // Another command's answer isn't the list.
    assert!(!w.replied(9, &Ok(Reply::Pong)));
    assert!(w.fetching());
    assert!(w.replied(
        1,
        &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![ws("a", "Alpha")],
            policy: ADMIN,
        }))
    ));
    assert!(w.loaded() && !w.fetching());
    assert_eq!(w.policy(), Some(ADMIN));

    // Made here, then pushed again (another tab of the same server
    // racing): once.
    assert!(w.replied(
        2,
        &Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(ws(
            "b", "Beta"
        ))))
    ));
    assert!(!w.pushed(&Push::WorkspaceCreated(ws("b", "Beta"))));
    // Made on another device.
    assert!(w.pushed(&Push::WorkspaceCreated(ws("c", "Gamma"))));
    let names: Vec<&str> = w.list().iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Beta", "Gamma"]);
    assert_eq!(w.get(id("c")).map(|w| w.name.as_str()), Some("Gamma"));
}

#[test]
fn a_workspace_joined_here_or_elsewhere_appears_once() {
    let mut w = Workspaces::default();
    w.asked(1);
    assert!(w.replied(
        2,
        &Ok(Reply::Directory(DirectoryReply::Joined(ws("j", "Joined"))))
    ));
    assert!(!w.pushed(&Push::WorkspaceJoined(ws("j", "Joined"))));
    assert!(w.pushed(&Push::WorkspaceJoined(ws("k", "Elsewhere"))));
    // The list was read before either join committed: both kept.
    w.replied(
        1,
        &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![ws("old", "Old")],
            policy: ADMIN,
        })),
    );
    let ids: Vec<WorkspaceId> = w.list().iter().map(|w| w.id).collect();
    assert_eq!(ids, ["old", "j", "k"].map(id));
    // Joining again answers with it: nothing changes.
    assert!(!w.replied(
        3,
        &Ok(Reply::Directory(DirectoryReply::Joined(ws("j", "Joined"))))
    ));
}

#[test]
fn a_fetch_keeps_what_was_made_meanwhile_and_failures_keep_the_list() {
    let mut w = Workspaces::default();
    w.asked(1);
    w.replied(
        2,
        &Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(ws(
            "new", "New",
        )))),
    );
    // The list was read before "New" committed.
    w.replied(
        1,
        &Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![ws("old", "Old")],
            policy: ADMIN,
        })),
    );
    let ids: Vec<WorkspaceId> = w.list().iter().map(|w| w.id).collect();
    assert_eq!(ids, ["old", "new"].map(id));

    w.asked(3);
    assert!(w.replied(
        3,
        &Err(ApiError::new(ErrorCode::Unavailable, "down").into())
    ));
    assert_eq!(w.error(), Some("down"));
    assert_eq!(w.list().len(), 2, "kept");
    assert_eq!(w.policy(), Some(ADMIN), "kept");

    w.clear();
    assert!(w.list().is_empty() && !w.loaded());
}

fn listed(w: &Workspaces) -> Vec<WorkspaceId> {
    w.list().iter().map(|w| w.id).collect()
}

fn directory(reply: DirectoryReply) -> Result<Reply, BackendError> {
    Ok(Reply::Directory(reply))
}

fn loaded(handles: &[&str]) -> Workspaces {
    let mut w = Workspaces::default();
    w.asked(1);
    w.replied(
        1,
        &directory(DirectoryReply::MyWorkspaces {
            workspaces: handles.iter().map(|h| ws(h, h)).collect(),
            policy: ADMIN,
        }),
    );
    w
}

#[test]
fn changes_replace_a_workspace_keeping_when_the_person_joined() {
    let mut w = loaded(&["a", "b"]);
    let renamed = Workspace {
        name: "Alpha".into(),
        joined_at_ms: 0,
        ..ws("a", "a")
    };
    assert!(w.pushed(&Push::WorkspaceUpdated(renamed.clone())));
    let a = w.get(id("a")).unwrap();
    assert_eq!((a.name.as_str(), a.joined_at_ms), ("Alpha", 1));
    assert!(!w.pushed(&Push::WorkspaceUpdated(renamed)), "the same");
    // The update's own answer; one the person isn't in is ignored.
    let handed = Workspace {
        owner_id: id("mei"),
        ..ws("b", "b")
    };
    assert!(w.replied(5, &directory(DirectoryReply::WorkspaceUpdated(handed))));
    assert_eq!(w.get(id("b")).unwrap().owner_id, id("mei"));
    assert!(!w.pushed(&Push::WorkspaceUpdated(ws("z", "z"))));
    assert_eq!(listed(&w), ["a", "b"].map(id));
}

#[test]
fn the_rail_moves_at_once_and_only_the_latest_answer_counts() {
    let mut w = loaded(&["a", "b", "c"]);
    assert!(w.reorder(&[id("c"), id("a")]));
    assert_eq!(listed(&w), ["c", "a", "b"].map(id));
    w.asked_reorder(2);
    assert!(!w.reorder(&[id("c"), id("a")]), "so already");
    assert!(w.reorder(&[id("b")]));
    w.asked_reorder(3);
    assert!(!w.is_latest_reorder(2) && w.is_latest_reorder(3));
    // The older move's answer: the newer order still shows.
    assert!(!w.replied(
        2,
        &directory(DirectoryReply::WorkspaceOrder(
            ["c", "a", "b"].map(id).to_vec()
        ))
    ));
    assert_eq!(listed(&w), ["b", "c", "a"].map(id));
    assert!(!w.replied(
        3,
        &directory(DirectoryReply::WorkspaceOrder(
            ["b", "c", "a"].map(id).to_vec()
        ))
    ));
    assert!(!w.take_stale());
    // From another device.
    assert!(w.pushed(&Push::WorkspacesReordered(vec![id("a")])));
    assert_eq!(listed(&w), ["a", "b", "c"].map(id));
    // The latest refused: the list is fetched again.
    w.reorder(&[id("c")]);
    w.asked_reorder(4);
    w.replied(4, &Err(ApiError::new(ErrorCode::Invalid, "no").into()));
    assert!(w.take_stale());
    assert!(!w.take_stale(), "taken");
}

#[test]
fn a_workspace_left_or_lost_goes_and_its_channels_are_forgotten() {
    use kizuna_client_core::backend::{Departure, MemberLeft};
    let left = |handle: &str, member_count| MemberLeft {
        workspace: id(handle),
        person: id("me"),
        departure: Departure::Left,
        reason: String::new(),
        member_count,
    };
    let mut w = loaded(&["a", "b", "c"]);
    w.asked_leave(2);
    assert!(w.replied(2, &directory(DirectoryReply::Left(left("a", 3)))));
    // Kicked from another: pushed.
    assert!(w.pushed(&Push::MemberLeft(MemberLeft {
        departure: Departure::Kicked,
        ..left("b", 2)
    })));
    assert!(!w.pushed(&Push::MemberLeft(left("b", 0))), "gone already");
    assert_eq!(listed(&w), [id("c")]);
    assert_eq!(w.take_gone(), ["a", "b"].map(id));
    assert!(w.take_gone().is_empty());
    // Someone kicked here: one member fewer, nothing gone.
    let mut c = ws("c", "c");
    c.member_count = 5;
    w.pushed(&Push::WorkspaceUpdated(c));
    assert!(w.replied(
        3,
        &directory(DirectoryReply::Left(MemberLeft {
            person: id("mei"),
            departure: Departure::Kicked,
            ..left("c", 4)
        }))
    ));
    assert_eq!(w.get(id("c")).unwrap().member_count, 4);

    // A list read before the leave committed doesn't bring it back; one
    // left on another device while away goes when the list comes.
    w.asked(4);
    w.asked_leave(5);
    w.replied(5, &directory(DirectoryReply::Left(left("c", 3))));
    assert_eq!(w.take_gone(), [id("c")]);
    w.replied(
        4,
        &directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![ws("c", "c")],
            policy: ADMIN,
        }),
    );
    assert!(w.list().is_empty());
    let mut w = loaded(&["a", "b"]);
    w.asked(6);
    w.replied(
        6,
        &directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![ws("b", "b")],
            policy: ADMIN,
        }),
    );
    assert_eq!(listed(&w), [id("b")]);
    assert_eq!(w.take_gone(), [id("a")]);
}
