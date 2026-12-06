//! Invite by username on the wire (slice 4.7): Ada finds Mei by name,
//! invites her; Mei's session hears `directory.invite_received`, finds it
//! in her invites and joins with it. Bo can't use Mei's code.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_identity::people;

use super::*;

#[tokio::test]
async fn an_invitee_hears_their_invite_and_joins() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let mei = node.sign_in("mei", "Mei's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let mei_id = uuid::Uuid::parse_str(&mei.principal.id).unwrap();
    sqlx::query("UPDATE identity.profiles SET display_name = 'Mei Chen' WHERE principal_id = $1")
        .bind(mei_id)
        .execute(&node.pool)
        .await
        .unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let (mut as_mei, _) = node.open_as(&mei.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    node.relay_all().await;

    send(
        &mut as_ada,
        &identity_command(
            1,
            people::SEARCH_PEOPLE,
            people::SearchPeople {
                query: "mei ch".into(),
                workspace_id: made.id.clone(),
                limit: 5,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("found")
    };
    assert_eq!(any.type_url, people::PEOPLE_TYPE);
    let found = people::People::decode(any.value.as_slice()).unwrap();
    assert_eq!(found.people.len(), 1);
    let person = &found.people[0];
    assert_eq!(
        person.profile.as_ref().unwrap().principal_id,
        mei_id.as_bytes()
    );
    assert!(!person.member && !person.invited);

    send(
        &mut as_ada,
        &identity_command(
            2,
            directory::INVITE_MEMBERS,
            directory::InviteMembers {
                workspace_id: made.id.clone(),
                principal_ids: vec![mei_id.as_bytes().to_vec()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("invited")
    };
    assert_eq!(any.type_url, directory::INVITES_SENT_TYPE);
    let sent = directory::InvitesSent::decode(any.value.as_slice()).unwrap();
    assert_eq!(sent.invited, [mei_id.as_bytes().to_vec()]);

    let heard = next_of(&mut as_mei, directory::INVITE_RECEIVED).await;
    let invite = directory::PersonalInvite::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(invite.workspace_id, made.id);
    assert_eq!(invite.invited_by, ada_id.as_bytes());

    send(
        &mut as_mei,
        &identity_command(
            3,
            directory::FETCH_MY_INVITES,
            directory::FetchMyInvites {}.encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_mei).await.result else {
        panic!("my invites")
    };
    let mine = directory::MyInvites::decode(any.value.as_slice()).unwrap();
    assert_eq!(mine.invites, std::slice::from_ref(&invite));

    let accept = |req_id| {
        identity_command(
            req_id,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite {
                code: invite.code.clone(),
            }
            .encode_to_vec(),
        )
    };
    send(&mut as_bo, &accept(4)).await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Error(_))
    ));
    send(&mut as_mei, &accept(5)).await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_mei).await.result else {
        panic!("joined")
    };
    let joined = directory::Workspace::decode(any.value.as_slice()).unwrap();
    assert_eq!((joined.id, joined.member_count), (made.id, 3));
}
