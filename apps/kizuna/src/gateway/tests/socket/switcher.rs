//! The quick switcher on the wire (slice 12.1): a member finds a channel
//! of their workspace by part of its name.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::search::{
    CHANNEL_MATCHES_TYPE, ChannelMatches, SEARCH_CHANNELS, SearchChannels,
};

use super::*;

#[tokio::test]
async fn the_switcher_answers_as_the_person_types() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;

    send(
        &mut as_bo,
        &identity_command(
            1,
            SEARCH_CHANNELS,
            SearchChannels {
                query: "gen".into(),
                ..SearchChannels::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("found")
    };
    assert_eq!(any.type_url, CHANNEL_MATCHES_TYPE);
    let found = ChannelMatches::decode(any.value.as_slice()).unwrap();
    assert_eq!(found.channels.len(), 1);
    assert_eq!(found.channels[0].name, "general");
    assert_eq!(found.channels[0].workspace_id, made.id);
    node.stop().await;
}
