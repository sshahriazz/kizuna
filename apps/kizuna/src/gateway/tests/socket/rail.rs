//! The rail's order on the wire (slice 4.4): Ada drags her rail on her
//! Mac; her phone hears the whole new order and lists her workspaces in
//! it. The same order again tells nobody; a workspace named twice is
//! refused.

use kizuna_contract_directory::{self as directory, Message as _};

use super::*;

async fn make(ws: &mut Client, req_id: u64, name: &str) -> Vec<u8> {
    send(
        ws,
        &identity_command(
            req_id,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: name.into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("made {name}")
    };
    directory::Workspace::decode(any.value.as_slice())
        .unwrap()
        .id
}

fn reorder(req_id: u64, ids: &[&Vec<u8>]) -> Frame {
    identity_command(
        req_id,
        directory::REORDER_WORKSPACES,
        directory::ReorderWorkspaces {
            workspace_ids: ids.iter().map(|id| (*id).clone()).collect(),
        }
        .encode_to_vec(),
    )
}

#[tokio::test]
async fn the_rail_order_follows_the_person() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let mac = node.sign_in_admin("ada", "Ada's Mac").await;
    let phone = node.sign_in_admin("ada", "Ada's Phone").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_phone, _) = node.open_as(&phone.token).await;
    let a = make(&mut on_mac, 1, "Alpha").await;
    let b = make(&mut on_mac, 2, "Beta").await;
    node.relay_all().await;

    // Beta dragged above Alpha.
    send(&mut on_mac, &reorder(3, &[&b, &a])).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("reordered")
    };
    assert_eq!(any.type_url, directory::WORKSPACE_ORDER_TYPE);
    let order = directory::WorkspaceOrder::decode(any.value.as_slice()).unwrap();
    assert_eq!(order.workspace_ids, [b.clone(), a.clone()]);
    let heard = next_of(&mut on_phone, directory::WORKSPACES_REORDERED).await;
    assert_eq!(
        directory::WorkspaceOrder::decode(heard.payload.as_slice()).unwrap(),
        order
    );

    // The phone lists them in that order.
    send(
        &mut on_phone,
        &identity_command(
            4,
            directory::FETCH_MY_WORKSPACES,
            directory::FetchMyWorkspaces {}.encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_phone).await.result else {
        panic!("my workspaces")
    };
    let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
    let ids: Vec<Vec<u8>> = mine.workspaces.into_iter().map(|w| w.id).collect();
    assert_eq!(ids, [b.clone(), a.clone()]);

    // The same order again: the reply, and no event (checked below: the
    // phone's next reorder event is the later change).
    send(&mut on_mac, &reorder(5, &[&b, &a])).await;
    assert!(matches!(
        reply_past_events(&mut on_mac).await.result,
        Some(reply::Result::Ok(_))
    ));

    // Named twice: refused, nothing changes.
    send(&mut on_mac, &reorder(6, &[&a, &a])).await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(e.message, directory::NAMED_TWICE);

    // Alpha back on top: the phone's next reorder event is this one, so
    // the repeat above told it nothing.
    send(&mut on_mac, &reorder(7, &[&a])).await;
    assert!(matches!(
        reply_past_events(&mut on_mac).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_of(&mut on_phone, directory::WORKSPACES_REORDERED).await;
    assert_eq!(
        directory::WorkspaceOrder::decode(heard.payload.as_slice())
            .unwrap()
            .workspace_ids,
        [a, b]
    );
}
