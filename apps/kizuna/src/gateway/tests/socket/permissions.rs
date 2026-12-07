//! Effective permissions on the wire (slice 10.3): Bo fetches what he may
//! do; Ada (the owner) shares kick_members with him and he hears
//! `access.permissions_changed` once SpiceDB has it, and finds it when he
//! fetches again; she mutes him in #general and he finds posting there
//! disabled, saying why and until when.

use kizuna_contract_access::{Message as _, channel_access as editor, permissions as p, roles};

use super::*;

async fn fetch(ws: &mut Client, id: u64, workspace: &[u8]) -> p::EffectivePermissions {
    let asked = p::FetchEffectivePermissions {
        workspace_id: workspace.to_vec(),
    };
    send(
        ws,
        &identity_command(id, p::FETCH_EFFECTIVE_PERMISSIONS, asked.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("permissions")
    };
    assert_eq!(any.type_url, p::EFFECTIVE_PERMISSIONS_TYPE);
    p::EffectivePermissions::decode(any.value.as_slice()).unwrap()
}

#[tokio::test]
async fn permission_changes_reach_the_person_with_why() {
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
    let general = made.default_channel.as_ref().unwrap().id.clone();

    let mine = fetch(&mut as_bo, 1, &made.id).await;
    assert!(!mine.owner);
    assert!(!mine.capabilities.contains(&"kick_members".to_owned()));
    let kick = mine
        .denied
        .iter()
        .find(|d| d.name == "kick_members")
        .unwrap();
    assert_eq!(kick.because(), p::Because::NotGranted);
    let in_general = mine
        .channels
        .iter()
        .find(|c| c.channel_id == general)
        .expect("Bo sees #general");
    assert!(in_general.allowed.contains(&"post".to_owned()));
    assert_eq!(fetch(&mut as_ada, 2, &made.id).await.my_position, i32::MAX);

    let grant = roles::Grant {
        workspace_id: made.id.clone(),
        capability: "kick_members".into(),
        principal_id: bo_id.as_bytes().to_vec(),
        ..roles::Grant::default()
    };
    send(
        &mut as_ada,
        &identity_command(3, roles::GRANT, grant.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("granted")
    };
    node.relay_all().await;
    let heard = next_of(&mut as_bo, p::PERMISSIONS_CHANGED).await;
    assert_eq!(
        p::PermissionsChanged::decode(heard.payload.as_slice())
            .unwrap()
            .workspace_id,
        made.id
    );
    let mine = fetch(&mut as_bo, 4, &made.id).await;
    assert!(mine.capabilities.contains(&"kick_members".to_owned()));

    let muting = editor::MuteMember {
        channel_id: general.clone(),
        principal_id: bo_id.as_bytes().to_vec(),
        duration: editor::MuteFor::Hour.into(),
        reason: String::new(),
    };
    send(
        &mut as_ada,
        &identity_command(5, editor::MUTE_MEMBER, muting.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Ok(_)) = reply_past_events(&mut as_ada).await.result else {
        panic!("muted")
    };
    node.relay_all().await;
    next_of(&mut as_bo, p::PERMISSIONS_CHANGED).await;
    let mine = fetch(&mut as_bo, 6, &made.id).await;
    let in_general = mine
        .channels
        .iter()
        .find(|c| c.channel_id == general)
        .expect("a muted member still sees it");
    assert!(!in_general.allowed.contains(&"post".to_owned()));
    let post = in_general.denied.iter().find(|d| d.name == "post").unwrap();
    assert_eq!(post.because(), p::Because::Muted);
    assert!(post.until_ms > 0);
    assert_eq!(p::explain(post.because()), "You're muted in this channel.");
    node.stop().await;
}
