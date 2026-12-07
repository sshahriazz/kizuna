//! Mentions on the wire (slice 7.4): a subscriber hears whom a message
//! mentions, as the server kept them, and the text as written.

use kizuna_contract_directory::{self as directory, Message as _};
use kizuna_contract_messaging::{self as messaging, mentions::user_token};

use super::*;

#[tokio::test]
async fn a_subscriber_hears_whom_a_message_mentions() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut ws, _) = node.open_as(&ada.token).await;
    send(
        &mut ws,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let general = made.default_channel.unwrap().id;
    node.relay_all().await;
    send(
        &mut ws,
        &identity_command(
            2,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: vec![general.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));

    // The owner: themself, a stranger (dropped) and @channel.
    let text = format!(
        "{} {} <!channel> standup",
        user_token(ada_id.as_bytes()),
        user_token(uuid::Uuid::now_v7().as_bytes())
    );
    send(
        &mut ws,
        &identity_command(
            3,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: text.clone(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_event(&mut ws).await;
    assert_eq!(heard.r#type, messaging::MESSAGE_POSTED);
    let message = messaging::MessagePosted::decode(heard.payload.as_slice())
        .unwrap()
        .message
        .unwrap();
    assert_eq!(message.body.unwrap().text, text);
    assert_eq!(message.mention_user_ids, [ada_id.as_bytes().to_vec()]);
    assert!(message.mention_role_ids.is_empty());
    assert!(message.mention_everyone && !message.mention_here);
    node.stop().await;
}

/// The `@` picker's two reads over the wire: members found by name, and
/// the workspace's roles.
#[tokio::test]
async fn the_picker_finds_members_and_roles() {
    use kizuna_contract_access as roles;

    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut ws, _) = node.open_as(&ada.token).await;
    send(
        &mut ws,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;

    send(
        &mut ws,
        &identity_command(
            2,
            directory::FETCH_MEMBERS,
            directory::FetchMembers {
                workspace_id: made.id.clone(),
                query: "AD".into(),
                ..directory::FetchMembers::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("the members")
    };
    assert_eq!(any.type_url, directory::MEMBERS_TYPE);
    let found = directory::Members::decode(any.value.as_slice()).unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.members[0].principal_id, ada_id.as_bytes().to_vec());

    send(
        &mut ws,
        &identity_command(
            3,
            roles::FETCH_ROLES,
            roles::FetchRoles {
                workspace_id: made.id.clone(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut ws).await.result else {
        panic!("the roles")
    };
    assert_eq!(any.type_url, roles::ROLES_TYPE);
    let listed = roles::Roles::decode(any.value.as_slice()).unwrap().roles;
    let names: Vec<&str> = listed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names.last(), Some(&"Member"));
    assert!(names.contains(&"Admin") && names.contains(&"Moderator"));

    // Not a member: refused.
    send(
        &mut ws,
        &identity_command(
            4,
            directory::FETCH_MEMBERS,
            directory::FetchMembers {
                workspace_id: uuid::Uuid::now_v7().as_bytes().to_vec(),
                ..directory::FetchMembers::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut ws).await.result else {
        panic!("refused")
    };
    assert_eq!(e.message, directory::NOT_A_MEMBER);
    node.stop().await;
}
