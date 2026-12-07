//! Link cards (slice 11.3) against a real PostgreSQL and SpiceDB, with the
//! files tests' team (an in-memory KEK) and a local page server, fetched
//! with the tests' fetcher (the real one never reaches loopback).

use std::future::IntoFuture as _;

use axum::Router;
use axum::http::header;
use axum::routing::get;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging as contract;
use uuid::Uuid;

use super::super::files::tests::Team;
use super::LINK_CARDS;
use crate::link_cards::{Fetcher, LinkCards};

const PAGE: &str = r#"<!doctype html><html><head>
<title>Fallback</title>
<meta property="og:title" content="Rail spacing, take three">
<meta property="og:site_name" content="Kizuna design">
<meta name="description" content="Notes on the rail.">
</head><body>never read</body></html>"#;

/// A local server with one page; its base URL.
async fn server() -> String {
    let app = Router::new().route(
        "/card",
        get(|| async { ([(header::CONTENT_TYPE, "text/html")], PAGE) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(axum::serve(listener, app).into_future());
    base
}

/// The team, its workspaces fetching with the tests' fetcher.
async fn team() -> Option<Team> {
    let mut t = Team::new(2).await?;
    t.w =
        t.w.clone()
            .with_link_cards(Some(LinkCards::new(Fetcher::for_local_tests())));
    Some(t)
}

impl Team {
    fn channel(&self) -> Uuid {
        Uuid::from_slice(&self.general).unwrap()
    }

    /// The link cards jobs waiting, with their args.
    async fn card_jobs(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT args::text FROM jobs.jobs WHERE kind = $1 AND state = 'available'
             ORDER BY id",
        )
        .bind(LINK_CARDS.name)
        .fetch_all(&self.world.pool)
        .await
        .unwrap()
    }

    /// `who`'s view of the channel's message `id`.
    async fn seen(&self, who: Uuid, id: &[u8]) -> contract::ChatMessage {
        let page = self
            .w
            .fetch_history(
                who,
                &contract::FetchHistory {
                    channel_id: self.general.clone(),
                    ..contract::FetchHistory::default()
                },
            )
            .await
            .unwrap();
        page.messages.into_iter().find(|m| m.id == id).unwrap()
    }

    async fn edit(&self, id: &[u8], text: &str) {
        self.w
            .edit_message(
                self.ada,
                &contract::EditMessage {
                    channel_id: self.general.clone(),
                    message_id: id.to_vec(),
                    body: Some(contract::Body {
                        text: text.into(),
                        rich: None,
                    }),
                },
            )
            .await
            .unwrap();
    }
}

/// A message with a link gets a job (its ids only), and the job its card:
/// stored once (a run again changes nothing), read by everyone with the
/// message. An edit without the link takes it away.
#[tokio::test]
async fn a_link_gets_its_card_after_the_send() {
    let Some(t) = team().await else {
        return;
    };
    let base = server().await;
    let link = format!("{base}/card");
    let sent = t
        .send(t.ada, &format!("Have a look: {link} (third try)"), &[])
        .await
        .unwrap();
    assert!(sent.link_cards.is_empty(), "made after the send");
    let jobs = t.card_jobs().await;
    assert_eq!(jobs.len(), 1);
    assert!(!jobs[0].contains("127.0.0.1"), "never the link in a job");

    let id = Uuid::from_slice(&sent.id).unwrap();
    let changed = t.w.make_link_cards(t.channel(), id).await.unwrap().unwrap();
    assert_eq!(changed.channel, t.channel());
    assert!(changed.event.seq > sent.seq);
    let card = contract::link_cards::LinkCard {
        url: link.clone(),
        site: "Kizuna design".into(),
        title: "Rail spacing, take three".into(),
        description: "Notes on the rail.".into(),
    };
    assert_eq!(changed.event.cards, vec![card.clone()]);
    assert_eq!(t.w.make_link_cards(t.channel(), id).await.unwrap(), None);
    assert_eq!(t.seen(t.bo, &sent.id).await.link_cards, vec![card]);

    // Stored sealed: the title isn't in the row.
    let ct: Vec<u8> =
        sqlx::query_scalar("SELECT cards_ct FROM messaging.link_cards WHERE message_id = $1")
            .bind(id)
            .fetch_one(&t.world.pool)
            .await
            .unwrap();
    assert!(!ct.windows(4).any(|w| w == b"Rail"));

    t.edit(&sent.id, "Never mind").await;
    assert_eq!(t.card_jobs().await.len(), 2, "it had cards: made again");
    let gone = t.w.make_link_cards(t.channel(), id).await.unwrap().unwrap();
    assert!(gone.event.cards.is_empty());
    assert!(t.seen(t.bo, &sent.id).await.link_cards.is_empty());
}

/// No links, no job; a link to cloud metadata gets no card; when the
/// workspace's admins turn cards off its cards go and nothing is fetched;
/// a deleted message's cards go with it.
#[tokio::test]
async fn cards_are_only_made_where_they_may_be() {
    let Some(t) = team().await else {
        return;
    };
    let base = server().await;
    let plain = t.send(t.ada, "No links here", &[]).await.unwrap();
    assert!(t.card_jobs().await.is_empty());
    let id_of = |m: &contract::ChatMessage| Uuid::from_slice(&m.id).unwrap();
    assert_eq!(
        t.w.make_link_cards(t.channel(), id_of(&plain))
            .await
            .unwrap(),
        None
    );

    let metadata = t
        .send(t.ada, "http://169.254.169.254/latest/meta-data/", &[])
        .await
        .unwrap();
    assert_eq!(
        t.w.make_link_cards(t.channel(), id_of(&metadata))
            .await
            .unwrap(),
        None
    );

    let carded = t.send(t.ada, &format!("{base}/card"), &[]).await.unwrap();
    let doomed = t.send(t.ada, &format!("{base}/card"), &[]).await.unwrap();
    for m in [&carded, &doomed] {
        assert!(
            t.w.make_link_cards(t.channel(), id_of(m))
                .await
                .unwrap()
                .is_some()
        );
    }

    // Deleted: its cards with it.
    t.w.delete_message(
        t.ada,
        &contract::DeleteMessage {
            channel_id: t.general.clone(),
            message_id: doomed.id.clone(),
        },
    )
    .await
    .unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM messaging.link_cards WHERE message_id = $1")
            .bind(id_of(&doomed))
            .fetch_one(&t.world.pool)
            .await
            .unwrap();
    assert_eq!(left, 0);
    assert_eq!(
        t.w.make_link_cards(t.channel(), id_of(&doomed))
            .await
            .unwrap(),
        None
    );

    // Turned off: only those who manage the workspace may, and then the
    // next run takes the cards away and fetches nothing.
    let off = directory::UpdateWorkspace {
        workspace_id: t.workspace.clone(),
        link_cards_off: Some(true),
        ..directory::UpdateWorkspace::default()
    };
    assert!(t.w.update_workspace(t.bo, &off).await.is_err());
    let done = t.w.update_workspace(t.ada, &off).await.unwrap();
    assert!(done.changed && done.workspace.link_cards_off);
    let cleared =
        t.w.make_link_cards(t.channel(), id_of(&carded))
            .await
            .unwrap()
            .unwrap();
    assert!(cleared.event.cards.is_empty());
    t.edit(&carded.id, &format!("Again: {base}/card")).await;
    assert_eq!(
        t.w.make_link_cards(t.channel(), id_of(&carded))
            .await
            .unwrap(),
        None
    );
    assert!(t.seen(t.bo, &carded.id).await.link_cards.is_empty());
}
