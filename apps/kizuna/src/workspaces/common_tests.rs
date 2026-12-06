//! Channels in common and a member's roles by id (slice 3.4) against a
//! real PostgreSQL and SpiceDB, as the workspace tests.

use kizuna_contract_authz::Rule;
use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_module_access::Who;
use uuid::Uuid;

use super::super::files::tests::Team;
use super::super::messages::bytes;
use super::super::tests::relay_all;
use super::super::{Error, Workspaces};

async fn common(w: &Workspaces, who: Uuid, ws: &[u8], other: Uuid) -> Result<Vec<Vec<u8>>, Error> {
    w.fetch_common_channels(
        who,
        &conv::FetchCommonChannels {
            workspace_id: ws.to_vec(),
            principal_id: bytes(other),
        },
    )
    .await
    .map(|c| c.channel_ids)
}

/// Ada and Bo share #general and #random; #random made private (Ada
/// keeps it as its manager), they share #general only, in either
/// direction. Asked about yourself: your channels. Someone outside has
/// none in common; a stranger may not ask.
#[tokio::test]
async fn channels_in_common_are_those_both_see() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let (w, ws) = (&t.w, t.workspace.as_slice());
    let list = w.fetch_channels(t.ada, ws).await.unwrap().channels;
    let random = list.iter().find(|c| c.name == "random").unwrap().id.clone();
    let both = common(w, t.ada, ws, t.bo).await.unwrap();
    assert_eq!(both.len(), 2);
    assert!(both.contains(&t.general) && both.contains(&random));

    let workspace = Uuid::from_slice(ws).unwrap();
    let base = t.access.store().base_role(workspace).await.unwrap();
    t.access
        .store()
        .remove_access(
            workspace,
            Uuid::from_slice(&random).unwrap(),
            Rule::Viewer,
            Who::Role(base),
        )
        .await
        .unwrap();
    relay_all(&t.access).await;
    assert_eq!(
        common(w, t.ada, ws, t.bo).await.unwrap(),
        std::slice::from_ref(&t.general)
    );
    assert_eq!(
        common(w, t.bo, ws, t.ada).await.unwrap(),
        std::slice::from_ref(&t.general)
    );
    assert_eq!(
        common(w, t.ada, ws, t.ada).await.unwrap().len(),
        2,
        "her own"
    );

    let outsider = Uuid::now_v7();
    assert!(common(w, t.ada, ws, outsider).await.unwrap().is_empty());
    assert_eq!(
        common(w, outsider, ws, t.ada).await,
        Err(Error::Forbidden(conv::NOT_A_MEMBER))
    );
    assert!(matches!(
        w.fetch_common_channels(t.ada, &conv::FetchCommonChannels::default())
            .await,
        Err(Error::Invalid(_))
    ));
    t.world.finish().await;
}

/// A profile card asks for one member's roles: only the people named come
/// back (those who aren't members left out), with their roles.
#[tokio::test]
async fn members_by_id_give_their_roles() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let ask = |ids: Vec<Vec<u8>>| directory::FetchMembers {
        workspace_id: t.workspace.clone(),
        principal_ids: ids,
        ..directory::FetchMembers::default()
    };
    let got =
        t.w.fetch_members(t.bo, &ask(vec![bytes(t.ada), bytes(Uuid::now_v7())]))
            .await
            .unwrap();
    assert_eq!(got.total, 1);
    assert_eq!(got.members[0].principal_id, bytes(t.ada));
    // As the full list has her.
    let all = t.w.fetch_members(t.bo, &ask(Vec::new())).await.unwrap();
    let listed = all.members.iter().find(|m| m.principal_id == bytes(t.ada));
    assert_eq!(Some(&got.members[0]), listed);
    let many = (0..=directory::MEMBERS_PAGE_MAX)
        .map(|_| bytes(Uuid::now_v7()))
        .collect();
    assert_eq!(
        t.w.fetch_members(t.bo, &ask(many)).await,
        Err(Error::Invalid(directory::TOO_MANY_MEMBERS.into()))
    );
    assert!(matches!(
        t.w.fetch_members(t.bo, &ask(vec![vec![1, 2]])).await,
        Err(Error::Invalid(_))
    ));
    t.world.finish().await;
}
