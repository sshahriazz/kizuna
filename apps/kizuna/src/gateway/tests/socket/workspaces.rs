//! Invites and channels, heard live by every member.

use super::*;

/// Slice 4.1's done-check: a server admin creates a workspace and
/// their other devices hear of it at once; with the default
/// setting everyone else is refused; the list shows it.
#[tokio::test]
async fn an_invite_is_previewed_signed_out_and_accepted_signed_in() {
    use kizuna_contract_directory::invites::{InviteError, InviteErrorCode, InvitePreview};
    use kizuna_contract_directory::{self as directory, Message as _};
    let Some(node) = DbNode::start().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let mac = node.sign_in("bo", "Bo's Mac").await;
    let pc = node.sign_in("bo", "Bo's PC").await;
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_pc, _) = node.open_as(&pc.token).await;
    send(
        &mut as_ada,
        &identity_command(
            1,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Book club".into(),
                kind: directory::Kind::Community.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    let ws = uuid::Uuid::from_slice(&made.id).unwrap();
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    // The invite (making one needs SpiceDB, covered in workspaces).
    kizuna_module_directory::Directory::new(node.pool.clone())
        .create_invite(&kizuna_module_directory::NewInvite {
            code: "8XK2PQ7M4D9R",
            workspace: ws,
            by: ada_id,
            expires_in_s: Some(3_600),
            max_uses: Some(5),
        })
        .await
        .unwrap()
        .expect("made");

    // Signed out, over HTTP: where it leads.
    let base = node.url.replace("ws://", "http://").replace(WS_PATH, "");
    let http = reqwest::Client::new();
    let got = http
        .get(directory::invites::preview_url(&base, "8xk2-pq7m-4d9r"))
        .send()
        .await
        .unwrap();
    assert_eq!(got.status(), 200);
    let preview: InvitePreview = got.json().await.unwrap();
    assert_eq!(preview.workspace_name, "Book club");
    assert_eq!(preview.workspace_kind, "community");
    assert_eq!(preview.member_count, 1);
    assert!(!preview.inviter.is_empty());
    assert!(preview.expires_at_ms.is_some() && preview.problem.is_none());
    assert_eq!(preview.icon_colour, None, "the default colour");
    // Its chosen icon colour, as its overview has it.
    sqlx::query(
        r#"UPDATE directory.workspaces SET settings = settings || '{"icon_colour": 5}'
           WHERE id = $1"#,
    )
    .bind(ws)
    .execute(&node.pool)
    .await
    .unwrap();
    let coloured: InvitePreview = http
        .get(directory::invites::preview_url(&base, "8XK2PQ7M4D9R"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(coloured.icon_colour, Some(5));
    let unknown = http
        .get(directory::invites::preview_url(&base, "ZZZZZZZZZZZZ"))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), 404);
    let why: InviteError = unknown.json().await.unwrap();
    assert_eq!(why.code, InviteErrorCode::Unknown);

    let accept = |req_id: u64, code: &str| {
        identity_command(
            req_id,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite { code: code.into() }.encode_to_vec(),
        )
    };
    // Joining needs a signed-in person.
    let (mut nobody, _) = open(&node.url).await;
    send(&mut nobody, &accept(1, "8XK2PQ7M4D9R")).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut nobody).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Unauthenticated);
    send(&mut on_mac, &accept(2, "not a code")).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(e.code(), ErrorCode::Invalid);

    // Bo joins on his Mac; his PC hears of it.
    send(&mut on_mac, &accept(3, "8XK2-PQ7M-4D9R")).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("joined")
    };
    assert_eq!(any.type_url, directory::WORKSPACE_TYPE);
    let joined = directory::Workspace::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (joined.name.as_str(), joined.member_count),
        ("Book club", 2)
    );
    let heard = next_event(&mut on_pc).await;
    assert_eq!(heard.r#type, directory::MEMBER_JOINED);
    let heard = directory::MemberJoined::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard.workspace.as_ref(), Some(&joined));
    send(
        &mut on_pc,
        &identity_command(4, directory::FETCH_MY_WORKSPACES, Vec::new()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
        panic!("Bo's list")
    };
    let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
    assert_eq!(mine.workspaces, vec![joined]);
    node.stop().await;
}

/// Slice 5.1's done-check: a team member creates a channel and every
/// other member hears of it live, on every connection but the one
/// that made it; a category reaches everyone too; someone outside
/// can't fetch the list; the list shows the new channel.
#[tokio::test]
async fn a_new_channel_reaches_every_member_live() {
    use kizuna_contract_conversation::{self as conv, Message as _};
    use kizuna_contract_directory as directory;
    let Some(node) = DbNode::start_with_spicedb().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let mac = node.sign_in("bo", "Bo's Mac").await;
    let pc = node.sign_in("bo", "Bo's PC").await;
    let cy = node.sign_in("cy", "Cy's Mac").await;
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_pc, _) = node.open_as(&pc.token).await;
    let (mut as_cy, _) = node.open_as(&cy.token).await;

    // Ada makes a team; Bo joins it with an invite.
    send(
        &mut as_ada,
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
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    assert_eq!(made.visibility(), directory::Visibility::Private);
    let ws = uuid::Uuid::from_slice(&made.id).unwrap();
    kizuna_module_directory::Directory::new(node.pool.clone())
        .create_invite(&kizuna_module_directory::NewInvite {
            code: "8XK2PQ7M4D9R",
            workspace: ws,
            by: uuid::Uuid::parse_str(&ada.principal.id).unwrap(),
            expires_in_s: Some(3_600),
            max_uses: Some(5),
        })
        .await
        .unwrap()
        .expect("made");
    send(
        &mut on_mac,
        &identity_command(
            2,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(&mut on_mac).await.result,
        Some(reply::Result::Ok(_))
    ));
    assert_eq!(
        next_event(&mut on_pc).await.r#type,
        directory::MEMBER_JOINED
    );
    node.relay_all().await;

    let fetch = |req_id: u64| {
        identity_command(
            req_id,
            conv::FETCH_CHANNELS,
            conv::FetchChannels {
                workspace_id: made.id.clone(),
            }
            .encode_to_vec(),
        )
    };
    // Someone outside can't see the list.
    send(&mut as_cy, &fetch(3)).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut as_cy).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, conv::NOT_A_MEMBER)
    );

    // Bo (a team member) makes #plans on his Mac.
    send(
        &mut on_mac,
        &identity_command(
            4,
            conv::CREATE_CHANNEL,
            conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "plans".into(),
                topic: "What's next".into(),
                ..conv::CreateChannel::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("the channel")
    };
    assert_eq!(any.type_url, conv::CHANNEL_TYPE);
    let plans = conv::Channel::decode(any.value.as_slice()).unwrap();
    assert_eq!(
        (
            plans.name.as_str(),
            plans.topic.as_str(),
            plans.member_count,
            plans.is_private,
            plans.can_post
        ),
        ("plans", "What's next", 1, false, true)
    );
    // In a team its creator is in it (5.2); nobody else yet.
    assert!(plans.joined);
    let theirs = conv::Channel {
        joined: false,
        ..plans.clone()
    };
    // Ada and Bo's PC hear of it; Cy doesn't.
    for ws in [&mut as_ada, &mut on_pc] {
        let heard = next_event(ws).await;
        assert_eq!(heard.r#type, conv::CHANNEL_CREATED);
        let heard = conv::ChannelCreated::decode(heard.payload.as_slice()).unwrap();
        assert_eq!(heard.channel.as_ref(), Some(&theirs));
    }
    // Bo's PC also hears he's in it.
    let heard = next_event(&mut on_pc).await;
    assert_eq!(heard.r#type, conv::joining::CHANNEL_MEMBER_ADDED);
    assert_eq!(
        conv::Channel::decode(heard.payload.as_slice()).unwrap(),
        plans
    );

    // A name in use is refused, with the contract's words.
    send(
        &mut on_pc,
        &identity_command(
            5,
            conv::CREATE_CHANNEL,
            conv::CreateChannel {
                workspace_id: made.id.clone(),
                name: "plans".into(),
                ..conv::CreateChannel::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut on_pc).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message),
        (ErrorCode::Invalid, conv::channel_taken("plans"))
    );

    // Categories are Admins'; Ada (the owner) makes one and Bo
    // hears of it on both devices.
    let category = |req_id: u64| {
        identity_command(
            req_id,
            conv::CREATE_CATEGORY,
            conv::CreateCategory {
                workspace_id: made.id.clone(),
                name: "Clients".into(),
            }
            .encode_to_vec(),
        )
    };
    send(&mut on_mac, &category(6)).await;
    let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
        panic!("refused")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, conv::NO_CATEGORIES)
    );
    send(&mut as_ada, &category(7)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_ada).await.result else {
        panic!("the category")
    };
    let clients = conv::Category::decode(any.value.as_slice()).unwrap();
    for ws in [&mut on_mac, &mut on_pc] {
        let heard = next_event(ws).await;
        assert_eq!(heard.r#type, conv::CATEGORY_CREATED);
        let heard = conv::CategoryCreated::decode(heard.payload.as_slice()).unwrap();
        assert_eq!(heard.category.as_ref(), Some(&clients));
    }

    // The list, as Bo sees it.
    node.relay_all().await;
    send(&mut on_pc, &fetch(8)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
        panic!("the list")
    };
    assert_eq!(any.type_url, conv::CHANNELS_TYPE);
    let list = conv::Channels::decode(any.value.as_slice()).unwrap();
    let names: Vec<&str> = list.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["general", "random", "plans"]);
    assert_eq!(list.categories, vec![clients]);
    assert_eq!(list.channel_list(), conv::ChannelList::Joined);
    assert!(list.may_create_channels && !list.may_create_categories);
    assert!(list.channels.iter().all(|c| c.can_post && c.joined));
    // #general and #random have both; #plans its creator (5.2).
    let counts: Vec<u32> = list.channels.iter().map(|c| c.member_count).collect();
    assert_eq!(counts, [2, 2, 1]);
    // A fetch gives the caller's own mention_everyone (a team's members
    // have it); the ChannelCreated event said false for everyone (7.4).
    assert!(list.channels.iter().all(|c| c.can_mention_everyone));
    assert!(!plans.can_mention_everyone);
    assert_eq!(
        list.channels[2],
        conv::Channel {
            can_mention_everyone: true,
            ..plans
        }
    );
    node.stop().await;
}
