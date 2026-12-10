//! Discover (slice 4.8) in and out of the wire: the listed communities, a
//! preview, joining without an invite, and the hidden list.

use kizuna_client_core::backend::{
    DirectoryCommand, DirectoryReply, DiscoverListing, DiscoverQuery, HiddenListing,
    WorkspaceCategory, WorkspacePreview,
};
use kizuna_contract_directory::{self as directory, discover};

use super::*;

const SPACE: [u8; 16] = [7; 16];
const ADMIN: [u8; 16] = [5; 16];

fn garden() -> discover::Discovered {
    discover::Discovered {
        id: SPACE.to_vec(),
        name: "Garden".into(),
        description: "Plants.".into(),
        icon_colour: None,
        member_count: 120,
        created_at_ms: 3,
        joined: false,
        category: WorkspaceCategory::Community.into(),
        language: "en".into(),
    }
}

fn garden_listed() -> DiscoverListing {
    DiscoverListing {
        id: id(&SPACE),
        name: "Garden".into(),
        description: "Plants.".into(),
        icon_colour: None,
        member_count: 120,
        created_at_ms: 3,
        joined: false,
        category: WorkspaceCategory::Community,
        language: "en".into(),
    }
}

#[test]
fn discover_round_trips() {
    let search = Command::Directory(DirectoryCommand::DiscoverWorkspaces(DiscoverQuery {
        query: "plant".into(),
        offset: 24,
        limit: 24,
        category: WorkspaceCategory::Community,
        language: "en".into(),
    }));
    let asked: discover::DiscoverWorkspaces = sent(&search, discover::DISCOVER_WORKSPACES);
    assert_eq!(
        asked,
        discover::DiscoverWorkspaces {
            query: "plant".into(),
            offset: 24,
            limit: 24,
            category: WorkspaceCategory::Community.into(),
            language: "en".into(),
        }
    );
    let page = discover::DiscoveredWorkspaces {
        workspaces: vec![garden()],
        total: 25,
    };
    assert_eq!(
        result(&search, yes(discover::DISCOVERED_WORKSPACES_TYPE, &page)),
        Ok(Reply::Directory(DirectoryReply::Discovered {
            listings: vec![garden_listed()],
            total: 25,
        }))
    );
    let refused = Some(reply::Result::Error(kizuna_contract_envelope::Error {
        code: ErrorCode::NotFound.into(),
        message: discover::NOT_LISTED.into(),
        ..kizuna_contract_envelope::Error::default()
    }));

    // A preview: the listing, its channels' names, and screening.
    let preview = Command::Directory(DirectoryCommand::PreviewWorkspace {
        workspace: id(&SPACE),
    });
    let asked: discover::PreviewWorkspace = sent(&preview, discover::PREVIEW_WORKSPACE);
    assert_eq!(asked.workspace_id, SPACE.to_vec());
    let shown = discover::WorkspacePreview {
        workspace: Some(garden()),
        channel_names: vec!["general".into(), "seeds".into()],
        rules_screening: true,
    };
    assert_eq!(
        result(&preview, yes(discover::WORKSPACE_PREVIEW_TYPE, &shown)),
        Ok(Reply::Directory(DirectoryReply::Preview(
            WorkspacePreview {
                listing: garden_listed(),
                channel_names: vec!["general".into(), "seeds".into()],
                rules_screening: true,
            }
        )))
    );
    assert_eq!(
        result(
            &preview,
            yes(
                discover::WORKSPACE_PREVIEW_TYPE,
                &discover::WorkspacePreview::default()
            )
        ),
        Err(BackendError::NotUnderstood),
        "no listing"
    );
    assert_eq!(
        result(&preview, refused),
        Err(BackendError::Api(ApiError::new(
            ErrorCode::NotFound,
            discover::NOT_LISTED
        )))
    );

    // Joining answers as accepting an invite does.
    let join = Command::Directory(DirectoryCommand::JoinWorkspace {
        workspace: id(&SPACE),
    });
    let asked: discover::JoinWorkspace = sent(&join, discover::JOIN_WORKSPACE);
    assert_eq!(asked.workspace_id, SPACE.to_vec());
    let joined = directory::Workspace {
        id: SPACE.to_vec(),
        name: "Garden".into(),
        kind: directory::Kind::Community.into(),
        owner_id: ADMIN.to_vec(),
        member_count: 121,
        me: Some(directory::Membership { joined_at_ms: 9 }),
        ..directory::Workspace::default()
    };
    let Ok(Reply::Directory(DirectoryReply::Joined(w))) =
        result(&join, yes(directory::WORKSPACE_TYPE, &joined))
    else {
        panic!("joined")
    };
    assert_eq!((w.member_count, w.joined_at_ms), (121, 9));
}

#[test]
fn the_hidden_list_round_trips() {
    let hide = Command::Directory(DirectoryCommand::SetDiscoverHidden {
        workspace: id(&SPACE),
        hidden: true,
    });
    let asked: discover::SetDiscoverHidden = sent(&hide, discover::SET_DISCOVER_HIDDEN);
    assert_eq!((asked.workspace_id, asked.hidden), (SPACE.to_vec(), true));
    let done = discover::DiscoverHidden {
        workspace_id: SPACE.to_vec(),
        hidden: true,
    };
    assert_eq!(
        result(&hide, yes(discover::DISCOVER_HIDDEN_TYPE, &done)),
        Ok(Reply::Directory(DirectoryReply::DiscoverHidden {
            workspace: id(&SPACE),
            hidden: true,
        }))
    );

    // From the start: no cursor; after a page: its last, both halves.
    let first = Command::Directory(DirectoryCommand::FetchDiscoverHidden {
        before: None,
        limit: 50,
    });
    let asked: discover::FetchDiscoverHidden = sent(&first, discover::FETCH_DISCOVER_HIDDEN);
    assert_eq!(
        asked,
        discover::FetchDiscoverHidden {
            before_ms: 0,
            before_id: Vec::new(),
            limit: 50,
        }
    );
    let next = Command::Directory(DirectoryCommand::FetchDiscoverHidden {
        before: Some((800, id(&SPACE))),
        limit: 50,
    });
    let asked: discover::FetchDiscoverHidden = sent(&next, discover::FETCH_DISCOVER_HIDDEN);
    assert_eq!((asked.before_ms, asked.before_id), (800, SPACE.to_vec()));

    let page = discover::HiddenWorkspaces {
        workspaces: vec![
            discover::HiddenWorkspace {
                workspace: Some(garden()),
                hidden_at_ms: 800,
                hidden_by: ADMIN.to_vec(),
            },
            // Without its listing: left out.
            discover::HiddenWorkspace::default(),
        ],
        more: true,
    };
    assert_eq!(
        result(&first, yes(discover::HIDDEN_WORKSPACES_TYPE, &page)),
        Ok(Reply::Directory(DirectoryReply::Hidden {
            listings: vec![HiddenListing {
                listing: garden_listed(),
                hidden_at_ms: 800,
                hidden_by: Some(id(&ADMIN)),
            }],
            more: true,
        }))
    );
    assert_eq!(
        result(&first, yes(discover::DISCOVER_HIDDEN_TYPE, &done)),
        Err(BackendError::NotUnderstood)
    );
}
