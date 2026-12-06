//! Security activity (slice 3.5) against a real PostgreSQL, as the
//! workspace tests: sign-ins and sessions ending recorded by the listener,
//! the identity server's events read once each, and a person reading
//! their own.

use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_audit as contract;
use kizuna_contract_identity::{DeviceInfo, Platform};
use kizuna_module_identity::FakeDirectory;
use uuid::Uuid;

use super::super::tests::{World, service};
use super::super::{Error, Workspaces};
use crate::audit::{Audited, IdpLoop};
use crate::gateway::registry::Sessions;

fn device(id: Option<String>) -> DeviceInfo {
    DeviceInfo {
        name: "Ada's Mac".into(),
        platform: Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: id,
    }
}

fn ask(kinds: &[contract::SecurityKind], limit: u32) -> contract::FetchAuditEvents {
    contract::FetchAuditEvents {
        kinds: kinds.iter().map(|k| (*k).into()).collect(),
        limit,
        ..contract::FetchAuditEvents::default()
    }
}

/// `minutes` ago in RFC 3339 (UTC), as the identity server writes times.
async fn ago(world: &World, minutes: i32) -> String {
    sqlx::query_scalar(
        r#"SELECT to_char((now() - make_interval(mins => $1)) AT TIME ZONE 'UTC',
                          'YYYY-MM-DD"T"HH24:MI:SS"Z"')"#,
    )
    .bind(minutes)
    .fetch_one(&world.pool)
    .await
    .unwrap()
}

/// `who`'s events once there are `n` (they're written just after the
/// sign-in, in a task of their own).
async fn events_once(w: &Workspaces, who: Uuid, n: u32) -> contract::AuditEvents {
    for _ in 0..100 {
        let found = w.fetch_audit_events(who, &ask(&[], 0)).await.unwrap();
        if found.events.len() >= n as usize {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{n} events never arrived");
}

/// A sign-in from a new device, one from a known one, and a sign-out are
/// recorded with the device and the session; Ada reads them newest first,
/// by kind and a page at a time; Bo reads none of them.
#[tokio::test]
async fn sign_ins_and_sign_outs_are_recorded_and_read_by_their_person() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    w.identity
        .listen(Audited::new(Sessions::default(), w.audit().clone()));
    let places = Arc::new(kizuna_module_identity::FakePlaces::default());
    let lagos: std::net::IpAddr = "102.89.1.1".parse().unwrap();
    places.set(lagos, "Lagos, Nigeria");
    w.identity.find_places_with(places);
    let first = w
        .identity
        .exchange_from("fake:ada:ada@example.com", &device(None), Some(lagos))
        .await
        .unwrap();
    let ada = Uuid::parse_str(&first.principal.id).unwrap();
    events_once(&w, ada, 1).await;
    let again = w
        .identity
        .exchange(
            "fake:ada:ada@example.com",
            &device(Some(first.device_id.to_string())),
        )
        .await
        .unwrap();
    assert_eq!(again.device_id, first.device_id);
    events_once(&w, ada, 2).await;
    w.identity.sign_out(first.session_id).await.unwrap();
    let all = events_once(&w, ada, 3).await;

    let actions: Vec<&str> = all.events.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            contract::SESSION_ENDED,
            contract::SIGNED_IN,
            contract::SIGNED_IN_NEW_DEVICE
        ]
    );
    assert!(!all.more);
    let ended = &all.events[0];
    assert_eq!(
        (
            ended.kind(),
            ended.detail.as_str(),
            ended.session_id.as_slice()
        ),
        (
            contract::SecurityKind::EndedSession,
            "Signed out",
            first.session_id.as_bytes().as_slice()
        )
    );
    let new = &all.events[2];
    assert_eq!(
        (
            new.kind(),
            new.source(),
            new.device.as_str(),
            new.detail.as_str(),
            new.count,
            new.place.as_str()
        ),
        (
            contract::SecurityKind::NewDevice,
            contract::Source::Kizuna,
            "Ada's Mac",
            "macOS · 0.1.0",
            1,
            "Lagos, Nigeria"
        )
    );
    assert!(
        all.events[1].place.is_empty(),
        "signed in from nowhere known"
    );

    // By kind; a page at a time, from where the last ended.
    let signed = w
        .fetch_audit_events(
            ada,
            &ask(
                &[
                    contract::SecurityKind::SignIn,
                    contract::SecurityKind::NewDevice,
                ],
                1,
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (signed.events.len(), signed.more, signed.total),
        (1, true, 2)
    );
    let last = &signed.events[0];
    let rest = w
        .fetch_audit_events(
            ada,
            &contract::FetchAuditEvents {
                before_ms: last.occurred_at_ms,
                before_id: last.id.clone(),
                ..ask(
                    &[
                        contract::SecurityKind::SignIn,
                        contract::SecurityKind::NewDevice,
                    ],
                    1,
                )
            },
        )
        .await
        .unwrap();
    assert_eq!(rest.events.len(), 1);
    assert!(!rest.more);
    assert_eq!(rest.events[0].action, contract::SIGNED_IN_NEW_DEVICE);

    // Only one's own.
    let bo = Uuid::now_v7();
    assert_eq!(
        w.fetch_audit_events(bo, &ask(&[], 0)).await.unwrap().total,
        0
    );

    // Refused: an unknown kind, half a cursor.
    for bad in [
        contract::FetchAuditEvents {
            kinds: vec![99],
            ..Default::default()
        },
        contract::FetchAuditEvents {
            kinds: vec![0],
            ..Default::default()
        },
        contract::FetchAuditEvents {
            before_ms: 5,
            ..Default::default()
        },
        contract::FetchAuditEvents {
            before_id: Uuid::now_v7().as_bytes().to_vec(),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            w.fetch_audit_events(ada, &bad).await,
            Err(Error::Invalid(_))
        ));
    }
    world.finish().await;
}

/// The identity server's events for people who use kizuna are written
/// once each, with what they mean; the read goes on from where it
/// stopped; a server that doesn't answer is tried again later; without
/// one there's nothing to read.
#[tokio::test]
async fn identity_server_events_are_read_once() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let w = service(&world, &access);
    let reading = IdpLoop {
        identity: w.identity.clone(),
        audit: w.audit().clone(),
        sessions: Sessions::default(),
    };
    assert_eq!(reading.read_once().await, Ok(None), "no directory");

    let directory = Arc::new(FakeDirectory::default());
    w.identity.recheck_with(directory.clone());
    let ada = Uuid::parse_str(
        &w.identity
            .exchange("fake:ada:ada@example.com", &device(None))
            .await
            .unwrap()
            .principal
            .id,
    )
    .unwrap();
    directory.happened(
        "ada",
        "user.human.password.check.failed",
        &ago(&world, 30).await,
    );
    directory.happened("ada", "user.human.mfa.otp.verified", &ago(&world, 20).await);
    directory.happened(
        "stranger",
        "user.human.password.changed",
        &ago(&world, 10).await,
    );
    directory.happened("ada", "user.human.username.changed", &ago(&world, 5).await);
    assert_eq!(reading.read_once().await, Ok(Some(3)), "the listed types");
    assert_eq!(
        reading.read_once().await,
        Ok(Some(1)),
        "the last again, once"
    );
    let read = w
        .fetch_audit_events(
            ada,
            &ask(
                &[
                    contract::SecurityKind::FailedSignIn,
                    contract::SecurityKind::MethodChange,
                ],
                0,
            ),
        )
        .await
        .unwrap();
    let got: Vec<(&str, contract::Source, &str)> = read
        .events
        .iter()
        .map(|e| (e.action.as_str(), e.source(), e.detail.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (
                contract::TWO_STEP_ADDED,
                contract::Source::Idp,
                "Authenticator app"
            ),
            (
                contract::SIGN_IN_FAILED,
                contract::Source::Idp,
                "Wrong password"
            ),
        ]
    );
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit.events WHERE source = 'idp'")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(count, 2, "not the stranger's, nothing twice");

    directory.happened(
        "ada",
        "user.human.passwordless.token.removed",
        &ago(&world, 1).await,
    );
    assert_eq!(reading.read_once().await, Ok(Some(2)));
    directory.set_down(true);
    assert!(reading.read_once().await.is_err());
    world.finish().await;
}
