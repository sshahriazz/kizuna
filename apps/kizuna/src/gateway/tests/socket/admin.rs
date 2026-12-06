//! Workspace creation and the session list.

use super::*;

#[tokio::test]
async fn admins_create_workspaces_and_everyone_else_is_refused() {
    use kizuna_contract_directory::{self as directory, Message as _};
    let Some(node) = DbNode::start().await else {
        return;
    };
    let mac = node.sign_in_admin("ada", "Ada's Mac").await;
    let pc = node.sign_in_admin("ada", "Ada's PC").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_pc, _) = node.open_as(&pc.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let create = |req_id: u64, name: &str, kind: directory::Kind| {
        identity_command(
            req_id,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: name.to_owned(),
                kind: kind.into(),
            }
            .encode_to_vec(),
        )
    };
    let fetch = |req_id: u64| identity_command(req_id, directory::FETCH_MY_WORKSPACES, Vec::new());
    let error_of = |reply: Reply| match reply.result {
        Some(reply::Result::Error(e)) => e,
        other => panic!("an error, got {other:?}"),
    };

    // A signed-out app may not ask.
    let (mut nobody, _) = open(&node.url).await;
    send(&mut nobody, &fetch(1)).await;
    assert_eq!(
        error_of(next_reply(&mut nobody).await).code(),
        ErrorCode::Unauthenticated
    );

    // Bo isn't an admin: told so before trying, refused if he tries.
    send(&mut as_bo, &fetch(2)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("Bo's list")
    };
    assert_eq!(any.type_url, directory::MY_WORKSPACES_TYPE);
    let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
    assert!(mine.workspaces.is_empty());
    let policy = mine.policy.unwrap();
    assert_eq!(
        policy.workspace_creation(),
        directory::WorkspaceCreation::Admins
    );
    assert!(!policy.may_create_workspaces);
    send(&mut as_bo, &create(3, "Bo's place", directory::Kind::Team)).await;
    let refused = error_of(next_reply(&mut as_bo).await);
    assert_eq!(refused.code(), ErrorCode::Forbidden);
    assert_eq!(refused.message, directory::ADMINS_ONLY);

    // A bad name is refused with why.
    send(&mut on_mac, &create(4, "   ", directory::Kind::Team)).await;
    let bad = error_of(next_reply(&mut on_mac).await);
    assert_eq!(bad.code(), ErrorCode::Invalid);
    assert_eq!(bad.message, "Give the workspace a name.");

    // Ada creates one on her Mac; her PC hears of it.
    send(
        &mut on_mac,
        &create(5, "  Design guild ", directory::Kind::Community),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("the workspace")
    };
    assert_eq!(any.type_url, directory::WORKSPACE_TYPE);
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    assert_eq!(made.name, "Design guild");
    assert_eq!(made.slug, "design-guild");
    assert_eq!(made.kind(), directory::Kind::Community);
    assert_eq!(made.member_count, 1);
    assert_eq!(
        made.owner_id,
        uuid::Uuid::parse_str(&mac.principal.id).unwrap().as_bytes()
    );
    assert_eq!(made.default_channel.as_ref().unwrap().name, "general");
    let heard = next_event(&mut on_pc).await;
    assert_eq!(heard.r#type, directory::WORKSPACE_CREATED);
    let heard = directory::WorkspaceCreated::decode(heard.payload.as_slice()).unwrap();
    assert_eq!(heard.workspace.as_ref(), Some(&made));

    // Both devices list it; Bo still has none.
    send(&mut on_pc, &fetch(6)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_pc).await.result else {
        panic!("Ada's list")
    };
    let mine = directory::MyWorkspaces::decode(any.value.as_slice()).unwrap();
    assert_eq!(mine.workspaces, vec![made.clone()]);
    assert!(mine.policy.unwrap().may_create_workspaces);
    send(&mut as_bo, &fetch(7)).await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut as_bo).await.result else {
        panic!("Bo's list")
    };
    assert!(
        directory::MyWorkspaces::decode(any.value.as_slice())
            .unwrap()
            .workspaces
            .is_empty()
    );

    // Everything SpiceDB needs is in the outbox, in one change.
    let (changes, ops): (i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT aggregate_seq), count(*) FROM access.authz_outbox WHERE aggregate_id = $1",
    )
    .bind(uuid::Uuid::from_slice(&made.id).unwrap())
    .fetch_one(&node.pool)
    .await
    .unwrap();
    assert_eq!(changes, 1, "one transaction");
    assert!(
        ops > 10,
        "owner, member, #general, roles, grants, access: {ops}"
    );
    node.stop().await;
}

/// Slice 3.3's done-check: a revoked device is disconnected in
/// under a second, and the person's other devices hear of it.
#[tokio::test]
async fn sessions_are_listed_and_a_revoked_device_is_signed_out_at_once() {
    use kizuna_contract_identity::sessions::{self, Message as _};
    let Some(node) = DbNode::start().await else {
        return;
    };
    let mac = node.sign_in("ana", "Ana's Mac").await;
    let pc = node.sign_in("ana", "Ana's PC").await;
    let (mut on_mac, _) = node.open_as(&mac.token).await;
    let (mut on_pc, _) = node.open_as(&pc.token).await;

    // A signed-out app may not ask.
    let (mut nobody, _) = open(&node.url).await;
    send(
        &mut nobody,
        &identity_command(1, sessions::FETCH_SESSIONS, Vec::new()),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut nobody).await.result else {
        panic!("unauthenticated")
    };
    assert_eq!(e.code(), ErrorCode::Unauthenticated);

    send(
        &mut on_mac,
        &identity_command(2, sessions::FETCH_SESSIONS, Vec::new()),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(&mut on_mac).await.result else {
        panic!("the list")
    };
    assert_eq!(any.type_url, sessions::SESSION_LIST_TYPE);
    let list = sessions::SessionList::decode(any.value.as_slice()).unwrap();
    let names: Vec<_> = list
        .sessions
        .iter()
        .map(|s| s.device_name.as_str())
        .collect();
    assert_eq!(names, ["Ana's Mac", "Ana's PC"], "this device first");
    assert!(list.sessions[0].is_current && !list.sessions[1].is_current);

    // Malformed: refused, nothing happens.
    send(
        &mut on_mac,
        &identity_command(3, sessions::REVOKE_SESSION, vec![0xff]),
    )
    .await;
    let Some(reply::Result::Error(e)) = next_reply(&mut on_mac).await.result else {
        panic!("invalid")
    };
    assert_eq!(e.code(), ErrorCode::Invalid);

    // Revoke the PC from the Mac.
    let revoke = sessions::RevokeSession {
        target: Some(sessions::Target::SessionId(
            pc.session_id.as_bytes().to_vec(),
        )),
    };
    let asked = std::time::Instant::now();
    send(
        &mut on_mac,
        &identity_command(4, sessions::REVOKE_SESSION, revoke.encode_to_vec()),
    )
    .await;
    let (bodies, code) = rest(&mut on_pc).await;
    let took = asked.elapsed();
    assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
    assert_eq!(code, Some(CloseCode::Policy));
    assert!(took < Duration::from_secs(1), "disconnected in {took:?}");

    // The Mac: the reply, and the event.
    let (answer, event) = reply_and_event(&mut on_mac).await;
    // (Security activity's push may have come first: slice 3.5.)
    assert_eq!(event.r#type.as_str(), sessions::SESSION_REVOKED);
    assert!(event.session_seq >= 1);
    assert_eq!(
        sessions::SessionRevoked::decode(event.payload.as_slice())
            .unwrap()
            .session_id,
        pc.session_id.as_bytes().to_vec()
    );
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("revoked")
    };
    assert_eq!(
        sessions::SessionsRevoked::decode(any.value.as_slice())
            .unwrap()
            .revoked,
        1
    );

    // A new sign-in elsewhere is announced to the Mac.
    let _phone = node.sign_in("ana", "Ana's Phone").await;
    let event = next_event(&mut on_mac).await;
    assert_eq!(event.r#type.as_str(), sessions::SESSION_OPENED);
    assert!(event.session_seq >= 2, "after the revoke's");
    let opened = sessions::SessionOpened::decode(event.payload.as_slice()).unwrap();
    assert_eq!(opened.session.unwrap().device_name, "Ana's Phone");

    // Every other session: the phone; the Mac stays.
    let all = sessions::RevokeSession {
        target: Some(sessions::Target::AllOthers(true)),
    };
    send(
        &mut on_mac,
        &identity_command(5, sessions::REVOKE_SESSION, all.encode_to_vec()),
    )
    .await;
    let (answer, _) = reply_and_event(&mut on_mac).await;
    let Some(reply::Result::Ok(any)) = answer.result else {
        panic!("revoked")
    };
    assert_eq!(
        sessions::SessionsRevoked::decode(any.value.as_slice())
            .unwrap()
            .revoked,
        1
    );
    node.stop().await;
}
