//! Preferences on the wire (slice 3.6): Ada's Mac changes her mode and
//! identity (C34) and collapses a category (and adds a sidebar section,
//! 5.5); her phone hears each change whole, the Mac only gets the reply;
//! the phone reads both back. A change that changes
//! nothing tells nobody; a bad one is refused.

use kizuna_contract_identity::preferences::{self as prefs, Message as _};
use kizuna_contract_identity::sections;

use super::*;

async fn answer<M: prost::Message + Default>(ws: &mut Client, type_url: &str) -> M {
    let Some(reply::Result::Ok(any)) = reply_past_events(ws).await.result else {
        panic!("{type_url}")
    };
    assert_eq!(any.type_url, type_url);
    M::decode(any.value.as_slice()).unwrap()
}

#[tokio::test]
async fn a_change_on_one_device_reaches_the_others() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let mac = node.sign_in("ada", "Ada's Mac").await;
    let phone = node.sign_in("ada", "Ada's Phone").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_phone, _) = node.open_as(&phone.token).await;

    let appearance = prefs::UpdatePreferences {
        set: Some(prefs::Preferences {
            mode: Some(prefs::Mode::Dark.into()),
            identity: Some(prefs::Identity::Sumi.into()),
            ..Default::default()
        }),
        reset_keybindings: Vec::new(),
        reset_text_size: false,
    };
    send(
        &mut on_mac,
        &identity_command(1, prefs::UPDATE_PREFERENCES, appearance.encode_to_vec()),
    )
    .await;
    let now: prefs::Preferences = answer(&mut on_mac, prefs::PREFERENCES_TYPE).await;
    assert_eq!(
        (now.mode(), now.identity(), now.version),
        (prefs::Mode::Dark, prefs::Identity::Sumi, 1)
    );
    let heard = next_of(&mut on_phone, prefs::PREFERENCES_UPDATED).await;
    let heard = prefs::PreferencesUpdated::decode(heard.payload.as_slice())
        .unwrap()
        .preferences
        .unwrap();
    assert_eq!(heard, now);

    let category = uuid::Uuid::now_v7().as_bytes().to_vec();
    let collapse = prefs::UpdateLayout {
        set: None,
        collapse_categories: vec![category.clone()],
        expand_categories: Vec::new(),
        // And a personal sidebar section (5.5).
        sections: vec![sections::SectionChange {
            change: Some(sections::Change::Add(sections::SidebarSection {
                id: uuid::Uuid::now_v7().as_bytes().to_vec(),
                workspace_id: uuid::Uuid::now_v7().as_bytes().to_vec(),
                name: "Clients".into(),
                ..Default::default()
            })),
        }],
    };
    send(
        &mut on_mac,
        &identity_command(2, prefs::UPDATE_LAYOUT, collapse.encode_to_vec()),
    )
    .await;
    let layout: prefs::LayoutState = answer(&mut on_mac, prefs::LAYOUT_TYPE).await;
    assert_eq!(
        layout.collapsed_category_ids,
        std::slice::from_ref(&category)
    );
    assert_eq!(layout.sections[0].name, "Clients");
    let heard = next_of(&mut on_phone, prefs::LAYOUT_UPDATED).await;
    assert_eq!(
        prefs::LayoutUpdated::decode(heard.payload.as_slice())
            .unwrap()
            .layout
            .unwrap(),
        layout
    );

    // The same again: answered, nobody told. A bad one: refused, and why.
    send(
        &mut on_mac,
        &identity_command(3, prefs::UPDATE_PREFERENCES, appearance.encode_to_vec()),
    )
    .await;
    let same: prefs::Preferences = answer(&mut on_mac, prefs::PREFERENCES_TYPE).await;
    assert_eq!(same.version, 1);
    let bad = prefs::UpdatePreferences {
        set: Some(prefs::Preferences {
            text_size_percent: Some(500),
            ..Default::default()
        }),
        reset_keybindings: Vec::new(),
        reset_text_size: false,
    };
    send(
        &mut on_mac,
        &identity_command(4, prefs::UPDATE_PREFERENCES, bad.encode_to_vec()),
    )
    .await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Invalid, prefs::BAD_TEXT_SIZE)
    );

    // The phone reads both back; nothing more came to it.
    send(
        &mut on_phone,
        &identity_command(1, prefs::FETCH_PREFERENCES, Vec::new()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_phone).await.result else {
        panic!("fetched")
    };
    assert_eq!(any.type_url, prefs::SYNCED_TYPE);
    let both = prefs::SyncedPreferences::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (both.preferences.unwrap(), both.layout.unwrap()),
        (now, layout)
    );
    node.stop().await;
}
