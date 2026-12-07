//! Formatted bodies (slice 6.4) through send, history, edit and
//! revisions, against a real PostgreSQL and SpiceDB, with an in-memory KEK.

use super::super::Error;
use super::super::files::tests::Team;
use super::super::messages::bytes;
use kizuna_contract_messaging::formatting::{BAD_LINK, block, run};
use kizuna_contract_messaging::{
    self as contract, BlockKind, Inline, MentionKind, MentionNode, RichText, inline::Node,
    mentions::user_token,
};

fn formatted(blocks: Vec<contract::Block>) -> contract::Body {
    contract::Body {
        text: "whatever the app says".into(),
        rich: Some(RichText { blocks }),
    }
}

fn send(
    t: &Team,
    body: contract::Body,
) -> impl std::future::Future<Output = Result<contract::ChatMessage, Error>> + '_ {
    let asked = contract::SendMessage {
        channel_id: t.general.clone(),
        body: Some(body),
        reply_to_id: Vec::new(),
        attachment_ids: Vec::new(),
        also_to_channel: false,
        new_post: None,
    };
    async move { t.w.send_message(t.ada, &asked).await.map(|p| p.message) }
}

/// Ada sends a formatted message mentioning Bo by node: stored as sent,
/// its plain text written by the server, Bo mentioned; history gives it
/// back whole. A `javascript:` link is refused and nothing is sent. An
/// edit to other formatting keeps the first as a revision.
#[tokio::test]
async fn formatted_bodies_are_checked_kept_and_read_back() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let mention = Inline {
        node: Some(Node::Mention(MentionNode {
            kind: MentionKind::User.into(),
            id: bytes(t.bo),
        })),
    };
    let mut code = block(BlockKind::Code, vec![run("cargo test", |_| {})]);
    code.lang = "sh".into();
    let blocks = vec![
        block(
            BlockKind::Paragraph,
            vec![
                run("Ship it", |r| r.bold = true),
                run(", ", |_| {}),
                mention,
            ],
        ),
        code,
    ];
    let sent = send(&t, formatted(blocks.clone())).await.unwrap();
    let body = sent.body.clone().unwrap();
    assert_eq!(
        body.text,
        format!("Ship it, {}\ncargo test", user_token(t.bo.as_bytes()))
    );
    assert_eq!(body.rich.as_ref().unwrap().blocks, blocks);
    assert_eq!(sent.mention_user_ids, vec![bytes(t.bo)]);

    let page =
        t.w.fetch_history(
            t.bo,
            &contract::FetchHistory {
                channel_id: t.general.clone(),
                ..contract::FetchHistory::default()
            },
        )
        .await
        .unwrap();
    let shown = page.messages.iter().find(|m| m.id == sent.id).unwrap();
    assert_eq!(shown.body.as_ref(), Some(&body));

    // Refused before anything is written.
    let bad = formatted(vec![block(
        BlockKind::Paragraph,
        vec![run("click", |r| r.link = "javascript:alert(1)".into())],
    )]);
    assert!(matches!(
        send(&t, bad).await,
        Err(Error::Invalid(why)) if why == BAD_LINK
    ));

    // Edited to a quote: the first formatting is the revision.
    let quote = formatted(vec![block(
        BlockKind::Quote,
        vec![run("shipped", |r| r.italic = true)],
    )]);
    t.w.edit_message(
        t.ada,
        &contract::EditMessage {
            channel_id: t.general.clone(),
            message_id: sent.id.clone(),
            body: Some(quote),
        },
    )
    .await
    .unwrap();
    let revisions =
        t.w.fetch_revisions(
            t.bo,
            &contract::FetchRevisions {
                channel_id: t.general.clone(),
                message_id: sent.id.clone(),
                ..contract::FetchRevisions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(revisions.revisions[0].body.as_ref(), Some(&body));
    t.world.finish().await;
}
