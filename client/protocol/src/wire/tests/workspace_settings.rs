//! A workspace's settings and owner (slice 4.6) and the rail's order (4.4)
//! in and out of the wire.

use kizuna_client_core::backend::{
    DirectoryCommand, DirectoryReply, WorkspaceAbout, WorkspaceCategory, WorkspaceChange,
    WorkspaceVisibility,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::Message as _;

use super::*;

const SPACE: [u8; 16] = [7; 16];
const OWNER: [u8; 16] = [9; 16];
const MEI: [u8; 16] = [8; 16];

/// The book club as the server sends it, about filled in.
fn book_club() -> directory::Workspace {
    directory::Workspace {
        id: SPACE.to_vec(),
        slug: "book-club".into(),
        name: "Book club".into(),
        kind: directory::Kind::Community.into(),
        owner_id: OWNER.to_vec(),
        member_count: 12,
        me: Some(directory::Membership { joined_at_ms: 42 }),
        visibility: directory::Visibility::Public.into(),
        description: "We read.".into(),
        icon_colour: Some(4),
        category: WorkspaceCategory::Education.into(),
        language: "pt-BR".into(),
        ..directory::Workspace::default()
    }
}

#[test]
fn a_settings_change_round_trips() {
    // Only what changes goes; a cleared colour is said so.
    let mut change = WorkspaceChange::of(id(&SPACE));
    change.name = Some("Readers".into());
    change.icon_colour = Some(None);
    change.default_channel = Some(id(&MEI));
    change.visibility = Some(WorkspaceVisibility::Private);
    change.category = Some(WorkspaceCategory::Science);
    let update = Command::Directory(DirectoryCommand::UpdateWorkspace(change.clone()));
    let asked: directory::UpdateWorkspace = sent(&update, directory::UPDATE_WORKSPACE);
    assert_eq!(
        asked,
        directory::UpdateWorkspace {
            workspace_id: SPACE.to_vec(),
            name: Some("Readers".into()),
            clear_icon_colour: true,
            default_channel_id: MEI.to_vec(),
            visibility: Some(directory::Visibility::Private.into()),
            category: Some(WorkspaceCategory::Science.into()),
            ..directory::UpdateWorkspace::default()
        }
    );
    // A colour set is sent as the colour; nothing else is.
    change = WorkspaceChange::of(id(&SPACE));
    change.icon_colour = Some(Some(2));
    change.description = Some("Books".into());
    change.language = Some("en".into());
    let asked: directory::UpdateWorkspace = sent(
        &Command::Directory(DirectoryCommand::UpdateWorkspace(change)),
        directory::UPDATE_WORKSPACE,
    );
    assert_eq!(
        (asked.icon_colour, asked.clear_icon_colour, asked.name),
        (Some(2), false, None)
    );
    assert_eq!(
        (asked.description.as_deref(), asked.language.as_deref()),
        (Some("Books"), Some("en"))
    );
    assert!(asked.default_channel_id.is_empty());

    // The answer is the workspace now, about and all.
    let Ok(Reply::Directory(DirectoryReply::WorkspaceUpdated(w))) =
        result(&update, yes(directory::WORKSPACE_TYPE, &book_club()))
    else {
        panic!("the workspace")
    };
    assert_eq!(
        w.about,
        WorkspaceAbout {
            description: "We read.".into(),
            icon_colour: Some(4),
            category: WorkspaceCategory::Education,
            language: "pt-BR".into(),
            icon: None,
        }
    );
    assert_eq!(w.joined_at_ms, 42);
    let refused = Some(reply::Result::Error(kizuna_contract_envelope::Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::NO_MANAGE.into(),
        ..kizuna_contract_envelope::Error::default()
    }));
    assert_eq!(result(&update, refused), forbidden(directory::NO_MANAGE));

    // Handing over answers the same way.
    let transfer = Command::Directory(DirectoryCommand::TransferOwnership {
        workspace: id(&SPACE),
        to: id(&MEI),
    });
    let asked: directory::TransferOwnership = sent(&transfer, directory::TRANSFER_OWNERSHIP);
    assert_eq!(
        (asked.workspace_id, asked.principal_id),
        (SPACE.to_vec(), MEI.to_vec())
    );
    let handed = directory::Workspace {
        owner_id: MEI.to_vec(),
        ..book_club()
    };
    let Ok(Reply::Directory(DirectoryReply::WorkspaceUpdated(w))) =
        result(&transfer, yes(directory::WORKSPACE_TYPE, &handed))
    else {
        panic!("the workspace")
    };
    assert_eq!(w.owner_id, id(&MEI));

    // Pushed to every member; the push has no membership in it.
    let push = directory::WorkspaceUpdated {
        workspace: Some(directory::Workspace {
            me: None,
            ..book_club()
        }),
    };
    let Some(Push::WorkspaceUpdated(w)) =
        pushed(directory::WORKSPACE_UPDATED, &push.encode_to_vec())
    else {
        panic!("a pushed workspace")
    };
    assert_eq!((w.joined_at_ms, w.about.icon_colour), (0, Some(4)));
    assert_eq!(
        pushed(
            directory::WORKSPACE_UPDATED,
            &directory::WorkspaceUpdated::default().encode_to_vec()
        ),
        None
    );
}

#[test]
fn the_rails_order_round_trips() {
    let order = vec![id(&MEI), id(&SPACE)];
    let reorder = Command::Directory(DirectoryCommand::ReorderWorkspaces {
        order: order.clone(),
    });
    let asked: directory::ReorderWorkspaces = sent(&reorder, directory::REORDER_WORKSPACES);
    assert_eq!(asked.workspace_ids, [MEI.to_vec(), SPACE.to_vec()]);
    let now = directory::WorkspaceOrder {
        workspace_ids: asked.workspace_ids,
    };
    assert_eq!(
        result(&reorder, yes(directory::WORKSPACE_ORDER_TYPE, &now)),
        Ok(Reply::Directory(DirectoryReply::WorkspaceOrder(
            order.clone()
        )))
    );
    assert_eq!(
        pushed(directory::WORKSPACES_REORDERED, &now.encode_to_vec()),
        Some(Push::WorkspacesReordered(order))
    );
    let broken = directory::WorkspaceOrder {
        workspace_ids: vec![vec![1, 2]],
    };
    assert_eq!(
        result(&reorder, yes(directory::WORKSPACE_ORDER_TYPE, &broken)),
        Err(BackendError::NotUnderstood)
    );
    assert_eq!(
        pushed(directory::WORKSPACES_REORDERED, &broken.encode_to_vec()),
        None,
        "a bad id: skipped"
    );
}
