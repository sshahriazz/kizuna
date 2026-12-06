//! Kicks on the wire (slice 4.5): Ada (the owner) kicks Bo; Bo's session
//! hears `directory.member_left` with the reason and his workspace list no
//! longer has it. Kicking him again answers the same and tells nobody.

use kizuna_contract_directory::{self as directory, Departure, Message as _};

use super::*;

#[tokio::test]
async fn a_kicked_member_hears_it_live() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let bo_id = uuid::Uuid::parse_str(&bo.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    node.relay_all().await;

    let kick = |req_id| {
        identity_command(
            req_id,
            directory::KICK_MEMBER,
            directory::KickMember {
                workspace_id: made.id.clone(),
                principal_id: bo_id.as_bytes().to_vec(),
                reason: "spam".into(),
            }
            .encode_to_vec(),
        )
    };
    send(&mut as_ada, &kick(1)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("kicked")
    };
    assert_eq!(any.type_url, directory::MEMBER_LEFT_TYPE);
    let answer = directory::MemberLeft::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (answer.departure(), answer.member_count),
        (Departure::Kicked, 1)
    );

    let heard = next_of(&mut as_bo, directory::MEMBER_LEFT).await;
    let heard = directory::MemberLeft::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard, answer);
    assert_eq!(heard.reason, "spam");

    send(
        &mut as_bo,
        &identity_command(
            2,
            directory::FETCH_MY_WORKSPACES,
            directory::FetchMyWorkspaces {}.encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("my workspaces")
    };
    assert!(
        directory::MyWorkspaces::decode(any.value.as_slice())
            .unwrap()
            .workspaces
            .is_empty()
    );

    // Again: the same answer, nothing changed (no count).
    send(&mut as_ada, &kick(3)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("kicked again")
    };
    let again = directory::MemberLeft::decode(any.value.as_slice()).unwrap();
    assert_eq!(again.member_count, 0);
}
