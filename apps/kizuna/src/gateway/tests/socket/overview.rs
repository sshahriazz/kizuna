//! Workspace settings on the wire (slice 4.6): Ada (the owner) renames the
//! workspace; Bo, a member, hears `directory.workspace_updated` with the
//! new name (without a membership: he keeps his own). Ada reads the
//! workspace's numbers.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;

#[tokio::test]
async fn a_rename_reaches_every_member() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    node.relay_all().await;

    send(
        &mut as_ada,
        &identity_command(
            1,
            directory::UPDATE_WORKSPACE,
            directory::UpdateWorkspace {
                workspace_id: made.id.clone(),
                name: Some("Atelier".into()),
                icon_colour: Some(2),
                ..directory::UpdateWorkspace::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("updated")
    };
    assert_eq!(any.type_url, directory::WORKSPACE_TYPE);
    let mine = directory::Workspace::decode(any.value.as_slice()).unwrap();
    assert_eq!((mine.name.as_str(), mine.icon_colour), ("Atelier", Some(2)));
    assert!(mine.me.is_some());

    let heard = next_of(&mut as_bo, directory::WORKSPACE_UPDATED).await;
    let heard = directory::WorkspaceUpdated::decode(heard.payload.as_slice())
        .unwrap()
        .workspace
        .unwrap();
    assert_eq!(
        (heard.name.as_str(), heard.icon_colour),
        ("Atelier", Some(2))
    );
    assert!(heard.me.is_none(), "each member keeps their own");
    assert_eq!(heard.id, made.id);

    // The numbers, for the owner.
    send(
        &mut as_ada,
        &identity_command(
            2,
            messaging::stats::FETCH_WORKSPACE_STATS,
            messaging::FetchWorkspaceStats {
                workspace_id: made.id.clone(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("stats")
    };
    assert_eq!(any.type_url, messaging::stats::WORKSPACE_STATS_TYPE);
    let numbers = messaging::WorkspaceStats::decode(any.value.as_slice()).unwrap();
    assert_eq!(numbers.member_count, 2);
    assert!(numbers.channel_count >= 1);
}
