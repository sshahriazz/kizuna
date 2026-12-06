//! Signed-in sessions, and signing out.

use super::*;

/// Sign in over HTTP, connect with the session, sign out, and be
/// told so on the next connect.
#[tokio::test]
async fn a_signed_in_app_is_welcomed_as_its_person_until_it_signs_out() {
    let Some(node) = DbNode::start().await else {
        return;
    };
    let session = node.sign_in("gw", "Test Mac").await;
    let (ws, w) = node.open_as(&session.token).await;
    assert_eq!(
        w.principal_id,
        uuid::Uuid::parse_str(&session.principal.id)
            .unwrap()
            .as_bytes()
    );
    assert_eq!(
        node.gateway.sessions().list()[0].principal.as_deref(),
        Some(session.principal.id.as_str())
    );

    // Signing out (over HTTP, or anywhere) closes its connections.
    node.identity.sign_out(session.session_id).await.unwrap();
    let mut ws = ws;
    let (bodies, code) = rest(&mut ws).await;
    assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
    assert_eq!(code, Some(CloseCode::Policy));

    let mut ws = connect(&node.url).await;
    send_hello_as(&mut ws, PROTOCOL, "0.1.0", session.token.as_bytes()).await;
    let (bodies, _) = rest(&mut ws).await;
    assert_eq!(signed_out(&bodies), Some(SignedOutReason::Revoked));
    node.stop().await;
}
