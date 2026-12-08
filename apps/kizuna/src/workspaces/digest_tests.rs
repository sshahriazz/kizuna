//! The email digest (slice 13.4) against a real PostgreSQL and SpiceDB, as
//! the workspace tests, with the fake mailer and identity directory; and,
//! with `KIZUNA_TEST_SMTP` (`host:port` of a Mailpit) set, over SMTP.

use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate as readstate;
use kizuna_module_identity::FakeDirectory;
use uuid::Uuid;

use super::super::files::tests::{Team, signed_in};
use super::super::messages::bytes;
use super::super::tests::{join, relay_all};
use super::super::{Error, Workspaces};
use super::{Digested, EMAIL_DIGEST, digest_job_of, digest_message_id};
use crate::mail::{FakeMailer, Links, Mail, Mailer};

/// The team, mailing through `mailer`, and an identity directory where
/// Ada and Cy have addresses; Cy joined too.
async fn setup(mailer: Arc<dyn Mailer>) -> Option<(Team, Workspaces, Uuid)> {
    let team = Team::new(4).await?;
    let links = Links::new("https://kizuna.example.org", &[1; 32]);
    let w = team.w.clone().with_mail(Some(Mail { mailer, links }));
    let directory = Arc::new(FakeDirectory::default());
    directory.set_email("ada", "ada@example.org");
    directory.set_email("cy", "cy@example.org");
    w.identity.recheck_with(directory);
    let cy = signed_in(&w, "cy").await;
    let made = kizuna_contract_directory::Workspace {
        id: team.workspace.clone(),
        owner_id: bytes(team.ada),
        ..Default::default()
    };
    join(&w, &team.access, &made, &[cy]).await;
    Some((team, w, cy))
}

async fn digest(
    w: &Workspaces,
    who: Uuid,
    every: readstate::EmailDigest,
) -> readstate::NotificationPrefs {
    w.set_notification_prefs(
        who,
        &readstate::SetNotificationPrefs {
            email_digest: every.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap();
}

/// Makes every digest due now (as if 08:00 came).
async fn make_due(team: &Team) {
    sqlx::query(
        "UPDATE readstate.digests SET due_at = date_trunc('second', now()) - interval '1 minute'",
    )
    .execute(&team.world.pool)
    .await
    .unwrap();
}

/// The digest jobs waiting: (person, due) and their arguments.
async fn queued(team: &Team) -> Vec<((Uuid, i64), String)> {
    let args: Vec<String> = sqlx::query_scalar(
        "SELECT args::text FROM jobs.jobs WHERE kind = $1 AND state = 'available' ORDER BY id",
    )
    .bind(EMAIL_DIGEST.name)
    .fetch_all(&team.world.pool)
    .await
    .unwrap();
    args.into_iter()
        .map(|a| (digest_job_of(&a).unwrap(), a))
        .collect()
}

async fn clear_jobs(team: &Team) {
    sqlx::query("DELETE FROM jobs.jobs WHERE kind = $1")
        .bind(EMAIL_DIGEST.name)
        .execute(&team.world.pool)
        .await
        .unwrap();
}

/// A daily digest tells of the unread mentions and DMs since the last,
/// naming who and where, never what was written; it goes once, to the
/// verified address; with nothing new, no address, or "never", nothing
/// goes; a failed send is tried again; the link turns it off.
#[tokio::test]
async fn a_daily_digest_tells_what_is_new_and_never_sends_nothing() {
    use readstate::EmailDigest as D;
    let fake = Arc::new(FakeMailer::default());
    let Some((team, w, cy)) = setup(fake.clone()).await else {
        return;
    };
    let (ada, bo) = (team.ada, team.bo);
    let general = team.general.clone();

    // Ada and Cy want it daily; Bo never chose.
    assert_eq!(digest(&w, ada, D::Daily).await.email_digest(), D::Daily);
    digest(&w, cy, D::Daily).await;
    let fetched = w.fetch_notification_prefs(ada).await.unwrap();
    assert_eq!(fetched.email_digest(), D::Daily);
    assert_eq!(
        w.fetch_notification_prefs(bo).await.unwrap().email_digest(),
        D::Never
    );

    // Bo mentions Ada and Cy, and writes to Ada twice in a DM.
    let (at_ada, at_cy) = (user_token(ada.as_bytes()), user_token(cy.as_bytes()));
    say(
        &w,
        bo,
        &general,
        &format!("{at_ada} {at_cy} the secret plan:\nhttps://evil.example/x"),
    )
    .await;
    let dm = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(ada)],
            },
        )
        .await
        .unwrap();
    relay_all(&team.access).await;
    say(&w, bo, &dm.channel_id, "private words").await;
    say(&w, bo, &dm.channel_id, "more private words").await;

    // Not due yet: nothing queued.
    assert_eq!(w.queue_digests().await.unwrap(), 0);
    make_due(&team).await;
    assert_eq!(w.queue_digests().await.unwrap(), 2);
    // Queued again before they ran: one job a person.
    assert_eq!(w.queue_digests().await.unwrap(), 0);
    let jobs = queued(&team).await;
    let people: Vec<Uuid> = jobs.iter().map(|((p, _), _)| *p).collect();
    assert!(people.contains(&ada) && people.contains(&cy) && !people.contains(&bo));
    for (_, args) in &jobs {
        assert!(
            !args.contains("secret") && !args.contains("private"),
            "{args}"
        );
    }

    for ((who, due), _) in &jobs {
        assert_eq!(w.send_digest(*who, *due).await.unwrap(), Digested::Sent);
        // Done once: the same job again does nothing.
        assert_eq!(w.send_digest(*who, *due).await.unwrap(), Digested::NotDue);
    }
    let sent = fake.sent();
    assert_eq!(sent.len(), 2);
    // Each with a Message-ID fixed by who and when it was due, so a
    // retry after a crash is the same message.
    for ((who, due), _) in &jobs {
        let id = digest_message_id(*who, *due);
        assert!(
            sent.iter()
                .any(|m| m.message_id.as_deref() == Some(id.as_str()))
        );
        assert_ne!(id, digest_message_id(*who, due + 1));
    }
    assert_ne!(sent[0].message_id, sent[1].message_id);
    let to_ada = sent.iter().find(|m| m.to == "ada@example.org").unwrap();
    assert_eq!(
        to_ada.subject,
        "Kizuna: 1 mention and 1 direct message unread"
    );
    for want in [
        "Hi ada@example.com,",
        "- bo@example.com mentioned you in #general (Studio)",
        "- bo@example.com: 2 unread messages",
        "this daily digest",
    ] {
        assert!(
            to_ada.text.contains(want),
            "{want} missing:\n{}",
            to_ada.text
        );
    }
    // Each with its snippet (13.4: the owner's decision), its mentions
    // named (these names look like addresses, so they are defused too), on
    // one line, its link defused; a DM's is its newest message's.
    for want in [
        "- bo@example.com mentioned you in #general (Studio)\n  \"[link] [link] the secret plan: [link]\"\n",
        "- bo@example.com: 2 unread messages\n  Latest: \"more private words\"\n",
    ] {
        assert!(
            to_ada.text.contains(want),
            "{want} missing:\n{}",
            to_ada.text
        );
    }
    assert!(!to_ada.text.contains("evil.example") && !to_ada.text.contains("\"private words"));
    let link = to_ada.unsubscribe.clone().unwrap();
    assert!(to_ada.text.contains(&link));
    let to_cy = sent.iter().find(|m| m.to == "cy@example.org").unwrap();
    assert_eq!(to_cy.subject, "Kizuna: 1 mention unread");
    clear_jobs(&team).await;

    // Due again with nothing new: nothing sent.
    make_due(&team).await;
    w.queue_digests().await.unwrap();
    for ((who, due), _) in queued(&team).await {
        assert_eq!(w.send_digest(who, due).await.unwrap(), Digested::NothingNew);
    }
    assert_eq!(fake.sent().len(), 2);
    clear_jobs(&team).await;

    // Bo has no address: told, nothing sent, schedule moved on.
    digest(&w, bo, D::Weekly).await;
    say(
        &w,
        ada,
        &general,
        &format!("{} ping", user_token(bo.as_bytes())),
    )
    .await;
    make_due(&team).await;
    w.queue_digests().await.unwrap();
    let bos = queued(&team)
        .await
        .into_iter()
        .find(|((p, _), _)| *p == bo)
        .unwrap()
        .0;
    assert_eq!(w.send_digest(bo, bos.1).await.unwrap(), Digested::NoAddress);
    assert_eq!(fake.sent().len(), 2);
    clear_jobs(&team).await;

    // The relay down: an error for the job to try again, still due; then
    // it goes.
    say(&w, bo, &general, &format!("{at_ada} again")).await;
    make_due(&team).await;
    w.queue_digests().await.unwrap();
    let adas = queued(&team)
        .await
        .into_iter()
        .find(|((p, _), _)| *p == ada)
        .unwrap()
        .0;
    fake.set_down(true);
    assert!(matches!(
        w.send_digest(ada, adas.1).await,
        Err(Error::Unavailable(_))
    ));
    fake.set_down(false);
    assert_eq!(w.send_digest(ada, adas.1).await.unwrap(), Digested::Sent);
    clear_jobs(&team).await;

    // Never: no row, nothing due, nothing queued for Ada.
    digest(&w, ada, D::Never).await;
    make_due(&team).await;
    w.queue_digests().await.unwrap();
    assert!(queued(&team).await.iter().all(|((p, _), _)| *p != ada));
    clear_jobs(&team).await;

    // The link: Ada's token turns hers off (Cy's stays); junk does nothing.
    digest(&w, ada, D::Weekly).await;
    let token = link.split("t=").nth(1).unwrap();
    assert!(w.digest_token_ok(token));
    let (who, prefs) = w.unsubscribe_digest(token).await.unwrap().unwrap();
    assert_eq!((who, prefs.email_digest()), (ada, D::Never));
    assert_eq!(
        w.fetch_notification_prefs(cy).await.unwrap().email_digest(),
        D::Daily
    );
    assert!(w.unsubscribe_digest("00ff").await.unwrap().is_none());
    assert!(!w.digest_token_ok(&token.replace('a', "b")));

    // Over HTTP: following the link only asks; the button (or a mail
    // client's one-click POST) turns it off; a bad link is refused.
    digest(&w, ada, D::Daily).await;
    let path = format!("{}?t={token}", readstate::UNSUBSCRIBE_PATH);
    let (status, csp, page) = route(&w, "GET", &path).await;
    assert_eq!(status, 200);
    assert!(csp.contains("default-src 'none'") && page.contains("method=\"post\""));
    assert_eq!(
        w.fetch_notification_prefs(ada)
            .await
            .unwrap()
            .email_digest(),
        D::Daily
    );
    let (status, _, page) = route(&w, "POST", &path).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        w.fetch_notification_prefs(ada)
            .await
            .unwrap()
            .email_digest(),
        D::Never
    );
    let bad = format!("{}?t=00ff", readstate::UNSUBSCRIBE_PATH);
    assert_eq!(route(&w, "POST", &bad).await.0, 400);
    assert_eq!(route(&w, "GET", readstate::UNSUBSCRIBE_PATH).await.0, 400);
    team.world.finish().await;
}

/// `method path` on the unsubscribe route: status, its CSP, the page.
async fn route(w: &Workspaces, method: &str, path: &str) -> (u16, String, String) {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt as _;
    let request = axum::http::Request::builder()
        .method(method)
        .uri(path)
        .body(Body::from("List-Unsubscribe=One-Click"))
        .unwrap();
    let router =
        crate::mail::unsubscribe::router(w.clone(), crate::gateway::registry::Sessions::default());
    let response = router.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let csp = response
        .headers()
        .get(axum::http::header::CONTENT_SECURITY_POLICY)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = to_bytes(response.into_body(), 1 << 16).await.unwrap();
    (status, csp, String::from_utf8_lossy(&body).into_owned())
}

/// The done-check against a real Mailpit: `KIZUNA_TEST_SMTP=host:port`
/// (its SMTP) and `KIZUNA_TEST_MAILPIT=http://host:port` (its API, no
/// login). Skipped without them.
#[tokio::test]
async fn a_daily_digest_arrives_in_mailpit() {
    let (Ok(smtp), Ok(api)) = (
        std::env::var("KIZUNA_TEST_SMTP"),
        std::env::var("KIZUNA_TEST_MAILPIT"),
    ) else {
        eprintln!("KIZUNA_TEST_SMTP / KIZUNA_TEST_MAILPIT not set: skipping");
        return;
    };
    let (host, port) = smtp.rsplit_once(':').unwrap();
    let relay = crate::mail::smtp::Smtp::new(&kizuna_config::SmtpConfig {
        host: host.into(),
        port: port.parse().unwrap(),
        tls: kizuna_config::SmtpTls::None,
        credentials: None,
        from: "Kizuna <noreply@example.org>".into(),
        public_url: "https://kizuna.example.org".into(),
        link_key: kizuna_config::Secret::new("k".repeat(32)),
    })
    .unwrap();
    let Some((team, w, _cy)) = setup(Arc::new(relay)).await else {
        return;
    };
    digest(&w, team.ada, readstate::EmailDigest::Daily).await;
    let at_ada = user_token(team.ada.as_bytes());
    say(
        &w,
        team.bo,
        &team.general,
        &format!("{at_ada} digest check"),
    )
    .await;
    make_due(&team).await;
    w.queue_digests().await.unwrap();
    for ((who, due), _) in queued(&team).await {
        assert_eq!(w.send_digest(who, due).await.unwrap(), Digested::Sent);
    }
    let listed: serde_json::Value =
        reqwest::get(format!("{api}/api/v1/search?query=to:ada@example.org"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    let subjects: Vec<&str> = listed["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["Subject"].as_str())
        .collect();
    assert!(
        subjects.contains(&"Kizuna: 1 mention unread"),
        "{subjects:?}"
    );
    team.world.finish().await;
}
