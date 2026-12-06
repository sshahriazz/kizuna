//! The inbox on the wire (slice 13.1): a mention shows in the person's
//! inbox with its text; marking it read on one device tells the other,
//! with the counts now.

use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate::{self as readstate, Message as _};

use super::*;

/// The next event of `kind`, past others.
async fn next_of(ws: &mut Client, kind: &str) -> kizuna_contract_envelope::Event {
    for _ in 0..10 {
        let e = next_event(ws).await;
        if e.r#type == kind {
            return e;
        }
    }
    panic!("no {kind}");
}

#[tokio::test]
async fn the_inbox_lists_a_mention_and_read_on_one_device_tells_the_other() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let ada_phone = node.sign_in_admin("ada", "Ada's phone").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut on_mac, _) = node.open_as(&ada.token).await;
    let (mut on_phone, _) = node.open_as(&ada_phone.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut on_mac, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;

    let text = format!("{} the deck?", user_token(ada_id.as_bytes()));
    send(
        &mut as_bo,
        &identity_command(
            1,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body { text: text.clone() }),
                reply_to_id: Vec::new(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));
    next_of(&mut on_mac, readstate::NOTIFICATION_CREATED).await;
    next_of(&mut on_phone, readstate::NOTIFICATION_CREATED).await;

    // The Mac's inbox: the mention, its text, one unread.
    send(
        &mut on_mac,
        &identity_command(
            2,
            readstate::FETCH_NOTIFICATIONS,
            readstate::FetchNotifications::default().encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("the inbox")
    };
    assert_eq!(any.type_url, readstate::NOTIFICATIONS_TYPE);
    let inbox = readstate::Notifications::decode(any.value.as_slice()).unwrap();
    assert_eq!(inbox.notifications.len(), 1);
    let n = &inbox.notifications[0];
    assert_eq!(
        (n.kind(), n.text.as_str()),
        (readstate::NotificationKind::Mention, text.as_str())
    );
    assert_eq!(inbox.unread.unwrap().mentions, 1);

    // Read on the Mac: its reply, and the phone hears it with the counts.
    send(
        &mut on_mac,
        &identity_command(
            3,
            readstate::SET_NOTIFICATIONS_READ,
            readstate::SetNotificationsRead {
                ids: vec![n.id.clone()],
                read: true,
                ..readstate::SetNotificationsRead::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut on_mac).await.result else {
        panic!("read")
    };
    assert_eq!(any.type_url, readstate::NOTIFICATIONS_UPDATED_TYPE);
    let heard = next_of(&mut on_phone, readstate::NOTIFICATION_UPDATED).await;
    let heard = readstate::NotificationsUpdated::decode(heard.payload.as_slice()).unwrap();
    assert_eq!((heard.ids, heard.read), (vec![n.id.clone()], true));
    assert_eq!(heard.unread.unwrap().all, 0);
    node.stop().await;
}
