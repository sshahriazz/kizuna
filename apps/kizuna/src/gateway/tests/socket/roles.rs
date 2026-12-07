//! Settings → Roles on the wire (slice 10.1): Ada (the owner) makes a role
//! and Bo, a member, hears it; she gives it a capability and Bo hears the
//! grant; Bo, who may not manage roles, is refused.

use kizuna_contract_access::{self as access, Message as _, roles};
use kizuna_contract_envelope::ErrorCode;

use super::*;

#[tokio::test]
async fn a_new_role_and_its_grant_reach_every_member() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;

    let create = roles::CreateRole {
        workspace_id: made.id.clone(),
        name: "Design".into(),
        mentionable: true,
        ..roles::CreateRole::default()
    };
    send(
        &mut as_ada,
        &identity_command(1, roles::CREATE_ROLE, create.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("a role")
    };
    assert_eq!(any.type_url, roles::ROLE_TYPE);
    let design = access::Role::decode(any.value.as_slice()).unwrap();
    assert_eq!((design.name.as_str(), design.position), ("Design", 1));
    let heard = next_of(&mut as_bo, roles::ROLE_CREATED).await;
    assert_eq!(
        access::Role::decode(heard.payload.as_slice()).unwrap(),
        design
    );

    let grant = roles::Grant {
        workspace_id: made.id.clone(),
        capability: "pin_messages".into(),
        role_id: design.id.clone(),
        ..roles::Grant::default()
    };
    send(
        &mut as_ada,
        &identity_command(2, roles::GRANT, grant.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("a grant")
    };
    assert_eq!(any.type_url, roles::WORKSPACE_GRANT_TYPE);
    let heard = next_of(&mut as_bo, roles::GRANT_SET).await;
    let heard = roles::WorkspaceGrant::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(
        (heard.capability.as_str(), heard.role_id.as_slice()),
        ("pin_messages", design.id.as_slice())
    );

    // Bo may not manage roles.
    send(
        &mut as_bo,
        &identity_command(3, roles::CREATE_ROLE, create.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_bo).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, roles::NO_MANAGE_ROLES)
    );
    node.stop().await;
}
