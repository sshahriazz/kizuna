//! The identity store and routes against a real PostgreSQL (18+). Each test
//! makes its own throwaway database from `KIZUNA_TEST_DATABASE_URL` (a role
//! that may create databases, e.g. `postgres://localhost:5432/postgres`) and
//! drops it after; without that variable the tests pass without running.

#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use kizuna_contract_identity::sessions::{Platform as WirePlatform, Session};
use kizuna_contract_identity::{
    ApiError, DeviceInfo, EXCHANGE_PATH, ErrorCode, ExchangeRequest, ME_PATH, Platform, Principal,
    SIGN_IN_CONFIG_PATH, SIGN_OUT_PATH, SignInConfig, SignedIn, USERNAME_PATH,
};
use kizuna_module_identity::{
    Ended, Error, FakeDirectory, FakeVerifier, Identity, RevokeTarget, SessionEnd, SessionListener,
    Settings, TokenVerifier as _, http, migrate, pending_migrations,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use tower::ServiceExt as _;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";

struct TestDb {
    admin: PgConnectOptions,
    name: String,
    pool: PgPool,
}

impl TestDb {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var(ENV) else {
            eprintln!("{ENV} not set: skipping");
            return None;
        };
        let admin: PgConnectOptions = url.parse().expect("KIZUNA_TEST_DATABASE_URL");
        let name = format!("kizuna_test_{}", uuid::Uuid::now_v7().simple());
        let mut conn = admin.connect().await.expect("connect to the test server");
        conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await
            .expect("create the test database");
        let pool = PgPoolOptions::new()
            .max_connections(16)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.expect("migrations");
        Some(Self { admin, name, pool })
    }

    async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.expect("connect");
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .expect("drop the test database");
    }

    fn identity(&self) -> Identity {
        Identity::new(
            self.pool.clone(),
            Arc::new(FakeVerifier),
            Settings {
                issuer: "https://idm.example".to_owned(),
                client_id: "desktop".to_owned(),
            },
        )
    }

    /// Signs in through the fake identity server, which is also the issuer
    /// the re-check asks about.
    fn identity_of_fake_issuer(&self) -> Identity {
        Identity::new(
            self.pool.clone(),
            Arc::new(FakeVerifier),
            Settings {
                issuer: FakeVerifier::ISSUER.to_owned(),
                client_id: "desktop".to_owned(),
            },
        )
    }
}

/// What the identity module told the gateway.
#[derive(Default)]
struct Heard {
    opened: std::sync::Mutex<Vec<(uuid::Uuid, Vec<u8>)>>,
    ended: std::sync::Mutex<Vec<(Vec<Ended>, SessionEnd)>>,
}

impl SessionListener for Heard {
    fn opened(&self, principal: uuid::Uuid, session: &Session, _new_device: bool) {
        self.opened
            .lock()
            .unwrap()
            .push((principal, session.id.clone()));
    }
    fn ended(&self, sessions: &[Ended], why: SessionEnd) {
        self.ended.lock().unwrap().push((sessions.to_vec(), why));
    }
}

impl Heard {
    fn take_ended(&self) -> Vec<(Vec<uuid::Uuid>, SessionEnd)> {
        std::mem::take(&mut *self.ended.lock().unwrap())
            .into_iter()
            .map(|(e, why)| (e.into_iter().map(|e| e.session_id).collect(), why))
            .collect()
    }
}

fn named(name: &str, platform: Platform) -> DeviceInfo {
    DeviceInfo {
        name: name.to_owned(),
        platform,
        app_version: "0.1.0".to_owned(),
        device_id: None,
    }
}

fn device(id: Option<&str>) -> DeviceInfo {
    DeviceInfo {
        name: "Polash's MacBook".to_owned(),
        platform: Platform::Macos,
        app_version: "0.1.0-dev.19".to_owned(),
        device_id: id.map(str::to_owned),
    }
}

#[tokio::test]
async fn the_first_sign_in_creates_the_person_and_later_ones_find_them() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let first = id
        .exchange("fake:s1:Polash@example.com", &device(None))
        .await
        .unwrap();
    assert!(first.created);
    assert_eq!(first.principal.username, "polash");
    assert!(!first.principal.username_confirmed);
    assert_eq!(first.principal.display_name, "Polash@example.com");

    // Same person, same device: same principal and device, a new session.
    let device_id = first.device_id.to_string();
    let again = id
        .exchange("fake:s1:Polash@example.com", &device(Some(&device_id)))
        .await
        .unwrap();
    assert!(!again.created);
    assert_eq!(again.principal.id, first.principal.id);
    assert_eq!(again.device_id, first.device_id);
    assert_ne!(again.token, first.token);
    assert_ne!(again.session_id, first.session_id);

    // Someone else claiming that device id gets a device of their own.
    let other = id
        .exchange("fake:s2:mary@example.com", &device(Some(&device_id)))
        .await
        .unwrap();
    assert_ne!(other.device_id, first.device_id);
    db.drop().await;
}

#[tokio::test]
async fn two_devices_signing_in_at_once_make_one_person() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let attempts = (0..12).map(|_| {
        let id = id.clone();
        tokio::spawn(async move {
            id.exchange("fake:race:racer@example.com", &device(None))
                .await
        })
    });
    let results: Vec<_> = futures_join(attempts).await;
    let principals: std::collections::BTreeSet<_> = results
        .iter()
        .map(|r| r.as_ref().unwrap().principal.id.clone())
        .collect();
    assert_eq!(principals.len(), 1, "one principal");
    assert_eq!(
        results
            .iter()
            .filter(|r| r.as_ref().unwrap().created)
            .count(),
        1
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM identity.principals")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "losers rolled back their principal");
    db.drop().await;
}

async fn futures_join<T: Send + 'static>(
    tasks: impl Iterator<Item = tokio::task::JoinHandle<T>>,
) -> Vec<T> {
    let mut out = Vec::new();
    for task in tasks.collect::<Vec<_>>() {
        out.push(task.await.unwrap());
    }
    out
}

#[tokio::test]
async fn taken_and_reserved_usernames_get_a_number() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let name = |token: &'static str| {
        let id = id.clone();
        async move {
            id.exchange(token, &device(None))
                .await
                .unwrap()
                .principal
                .username
        }
    };
    assert_eq!(name("fake:a:sam@one.example").await, "sam");
    assert_eq!(name("fake:b:sam@two.example").await, "sam2");
    assert_eq!(name("fake:c:sam@three.example").await, "sam3");
    assert_eq!(name("fake:d:admin@example.com").await, "admin2");
    assert_eq!(name("fake:e:李雷").await, "___");
    assert_eq!(name("fake:f").await, "member");
    db.drop().await;
}

#[tokio::test]
async fn sessions_resolve_until_signed_out_expired_or_the_account_is_disabled() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let a = id
        .exchange("fake:s1:ana@example.com", &device(None))
        .await
        .unwrap();
    let resolved = id.resolve(&a.token).await.unwrap();
    assert_eq!(resolved.session_id, a.session_id);
    assert_eq!(resolved.principal_id.to_string(), a.principal.id);

    let unknown = format!("kzs_{}", "A".repeat(43));
    for token in ["", "nonsense", unknown.as_str()] {
        assert_eq!(
            id.resolve(token).await,
            Err(Error::Unauthenticated(SessionEnd::Unknown))
        );
    }

    // Idle past 90 days.
    let b = id
        .exchange("fake:s1:ana@example.com", &device(None))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE identity.sessions SET idle_expires_at = now() - interval '1 second' WHERE id = $1",
    )
    .bind(b.session_id)
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        id.resolve(&b.token).await,
        Err(Error::Unauthenticated(SessionEnd::Expired))
    );

    // Use extends the idle expiry, never past the absolute one.
    let c = id
        .exchange("fake:s1:ana@example.com", &device(None))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE identity.sessions SET last_seen_at = now() - interval '2 hours',
           idle_expires_at = now() + interval '1 day', absolute_expires_at = now() + interval '2 days'
         WHERE id = $1",
    )
    .bind(c.session_id)
    .execute(&db.pool)
    .await
    .unwrap();
    id.resolve(&c.token).await.unwrap();
    let capped: bool = sqlx::query_scalar(
        "SELECT idle_expires_at = absolute_expires_at AND last_seen_at > now() - interval '1 minute'
         FROM identity.sessions WHERE id = $1",
    )
    .bind(c.session_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(capped);

    id.sign_out(a.session_id).await.unwrap();
    assert_eq!(
        id.resolve(&a.token).await,
        Err(Error::Unauthenticated(SessionEnd::Revoked))
    );

    // A suspended person: sessions stop, and so does signing in.
    sqlx::query("UPDATE identity.principals SET status = 'suspended'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(id.resolve(&c.token).await, Err(Error::AccountDisabled));
    assert!(matches!(
        id.exchange("fake:s1:ana@example.com", &device(None)).await,
        Err(Error::AccountDisabled)
    ));
    db.drop().await;
}

#[tokio::test]
async fn a_username_is_confirmed_once_then_fixed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let a = id
        .exchange("fake:a:ana@example.com", &device(None))
        .await
        .unwrap();
    let b = id
        .exchange("fake:b:bob@example.com", &device(None))
        .await
        .unwrap();
    let (a_id, b_id) = (
        uuid::Uuid::parse_str(&a.principal.id).unwrap(),
        uuid::Uuid::parse_str(&b.principal.id).unwrap(),
    );
    assert!(matches!(
        store.confirm_username(a_id, "No Caps").await,
        Err(Error::UsernameInvalid(_))
    ));
    assert!(matches!(
        store.confirm_username(a_id, "here").await,
        Err(Error::UsernameInvalid(_))
    ));
    assert_eq!(
        store.confirm_username(a_id, "bob").await,
        Err(Error::UsernameTaken)
    );
    let kept = store.confirm_username(a_id, "ana.k").await.unwrap();
    assert_eq!(
        (kept.username.as_str(), kept.username_confirmed),
        ("ana.k", true)
    );
    assert_eq!(
        store.confirm_username(a_id, "ana").await,
        Err(Error::UsernameFixed)
    );
    // Keeping the proposal as it is works too.
    assert!(
        store
            .confirm_username(b_id, "bob")
            .await
            .unwrap()
            .username_confirmed
    );
    db.drop().await;
}

#[tokio::test]
async fn migrations_run_twice_and_report_nothing_pending() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    assert!(pending_migrations(&db.pool).await.unwrap().is_empty());
    migrate(&db.pool).await.unwrap();
    // A database that never ran them has everything pending.
    sqlx::query("DROP SCHEMA identity CASCADE")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        pending_migrations(&db.pool).await.unwrap(),
        vec![1, 2, 3, 4, 5, 6, 7]
    );
    db.drop().await;
}

async fn call(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match body {
        Some(json) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn the_routes_sign_in_confirm_and_sign_out() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let app = http::router(db.identity());

    let (status, config) = call(&app, "GET", SIGN_IN_CONFIG_PATH, None, None).await;
    let config: SignInConfig = serde_json::from_value(config).unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (config.issuer.as_str(), config.client_id.as_str()),
        ("https://idm.example", "desktop")
    );
    assert!(config.scopes.contains(&"openid".to_owned()));

    let exchange = |token: &str| {
        serde_json::to_value(ExchangeRequest {
            id_token: token.to_owned(),
            device: device(None),
        })
        .unwrap()
    };
    let (status, body) = call(&app, "POST", EXCHANGE_PATH, None, Some(exchange("forged"))).await;
    let error: ApiError = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, error.code),
        (StatusCode::UNAUTHORIZED, ErrorCode::InvalidToken)
    );
    let (status, body) = call(
        &app,
        "POST",
        EXCHANGE_PATH,
        None,
        Some(serde_json::json!({"id_token": 1})),
    )
    .await;
    let error: ApiError = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::Invalid)
    );

    let (status, body) = call(
        &app,
        "POST",
        EXCHANGE_PATH,
        None,
        Some(exchange("fake:z:zoe@example.com")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let signed_in: SignedIn = serde_json::from_value(body).unwrap();
    assert!(signed_in.created && signed_in.session_token.starts_with("kzs_"));
    let token = signed_in.session_token.as_str();

    let (status, me) = call(&app, "GET", ME_PATH, Some(token), None).await;
    let me: Principal = serde_json::from_value(me).unwrap();
    assert_eq!((status, me.username.as_str()), (StatusCode::OK, "zoe"));
    assert_eq!(
        call(&app, "GET", ME_PATH, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );

    let pick = |name: &str| Some(serde_json::json!({"username": name}));
    let (status, body) = call(&app, "POST", USERNAME_PATH, Some(token), pick("Zoe!")).await;
    let error: ApiError = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, error.code),
        (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::UsernameInvalid)
    );
    let (status, body) = call(&app, "POST", USERNAME_PATH, Some(token), pick("zoe.w")).await;
    let kept: Principal = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, kept.username.as_str(), kept.username_confirmed),
        (StatusCode::OK, "zoe.w", true)
    );
    let (status, body) = call(&app, "POST", USERNAME_PATH, Some(token), pick("zoe")).await;
    let error: ApiError = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, error.code),
        (StatusCode::CONFLICT, ErrorCode::UsernameFixed)
    );

    assert_eq!(
        call(&app, "POST", SIGN_OUT_PATH, Some(token), None).await.0,
        StatusCode::NO_CONTENT
    );
    let (status, body) = call(&app, "GET", ME_PATH, Some(token), None).await;
    let error: ApiError = serde_json::from_value(body).unwrap();
    assert_eq!(
        (status, error.code),
        (StatusCode::UNAUTHORIZED, ErrorCode::Unauthenticated)
    );
    db.drop().await;
}

#[tokio::test]
async fn sign_in_attempts_are_rate_limited_per_address() {
    // No database needed: the limit comes before any work. A lazy pool
    // to nowhere proves it.
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://127.0.0.1:9/none")
        .unwrap();
    let id = Identity::new(
        pool,
        Arc::new(FakeVerifier),
        Settings {
            issuer: "https://idm.example".into(),
            client_id: "desktop".into(),
        },
    );
    let app = http::router(id);
    let body = serde_json::json!({"id_token": "forged", "device": device(None)});
    let mut statuses = Vec::new();
    for _ in 0..8 {
        statuses.push(
            call(&app, "POST", EXCHANGE_PATH, None, Some(body.clone()))
                .await
                .0,
        );
    }
    assert!(
        statuses[..5].iter().all(|s| *s == StatusCode::UNAUTHORIZED),
        "{statuses:?}"
    );
    assert_eq!(statuses[7], StatusCode::TOO_MANY_REQUESTS);
    // The fake verifier is what refused them, not the database.
    assert!(FakeVerifier.verify("forged").await.is_err());
}

#[tokio::test]
async fn sessions_are_listed_this_device_first_and_revoked_one_or_all_others() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let heard = Arc::new(Heard::default());
    id.listen(heard.clone());
    let mac = id
        .exchange(
            "fake:ana:ana@example.com",
            &named("Ana's MacBook", Platform::Macos),
        )
        .await
        .unwrap();
    let pc = id
        .exchange(
            "fake:ana:ana@example.com",
            &named("Ana's PC", Platform::Windows),
        )
        .await
        .unwrap();
    let laptop = id
        .exchange(
            "fake:ana:ana@example.com",
            &named("Framework", Platform::Linux),
        )
        .await
        .unwrap();
    let bo = id
        .exchange(
            "fake:bo:bo@example.com",
            &named("Bo's Mac", Platform::Macos),
        )
        .await
        .unwrap();
    let ana: uuid::Uuid = mac.principal.id.parse().unwrap();
    assert_eq!(
        heard.opened.lock().unwrap().len(),
        4,
        "every new session is announced"
    );
    assert_eq!(
        heard.opened.lock().unwrap()[1],
        (ana, pc.session_id.as_bytes().to_vec())
    );

    let listed = id.fetch_sessions(ana, pc.session_id).await.unwrap();
    assert_eq!(listed.len(), 3, "only Ana's");
    assert_eq!(
        listed[0].id,
        pc.session_id.as_bytes().to_vec(),
        "this device first"
    );
    assert!(listed[0].is_current);
    assert!(listed[1..].iter().all(|s| !s.is_current));
    assert_eq!(
        (listed[0].device_name.as_str(), listed[0].platform()),
        ("Ana's PC", WirePlatform::Windows)
    );
    assert!(
        listed
            .iter()
            .all(|s| s.place.is_empty() && s.last_seen_at_ms > 0)
    );

    // Someone else's session counts as gone, and stays signed in.
    assert_eq!(
        id.revoke(ana, mac.session_id, RevokeTarget::One(bo.session_id))
            .await
            .unwrap(),
        0
    );
    id.resolve(&bo.token).await.unwrap();

    // One, then again (idempotent).
    assert_eq!(
        id.revoke(ana, mac.session_id, RevokeTarget::One(pc.session_id))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        id.revoke(ana, mac.session_id, RevokeTarget::One(pc.session_id))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        id.resolve(&pc.token).await,
        Err(Error::Unauthenticated(SessionEnd::Revoked))
    );
    assert_eq!(
        heard.take_ended(),
        vec![(vec![pc.session_id], SessionEnd::Revoked)]
    );

    // Every other: the laptop; the Mac stays.
    assert_eq!(
        id.revoke(ana, mac.session_id, RevokeTarget::AllOthers)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        heard.take_ended(),
        vec![(vec![laptop.session_id], SessionEnd::Revoked)]
    );
    let left = id.fetch_sessions(ana, mac.session_id).await.unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].is_current);

    // Signing out is heard too.
    id.sign_out(mac.session_id).await.unwrap();
    assert_eq!(
        heard.take_ended(),
        vec![(vec![mac.session_id], SessionEnd::Revoked)]
    );
    id.sign_out(mac.session_id).await.unwrap();
    assert!(heard.take_ended().is_empty(), "nothing ended twice");
    db.drop().await;
}

#[tokio::test]
async fn accounts_turned_off_at_the_identity_server_lose_their_sessions() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity_of_fake_issuer();
    let heard = Arc::new(Heard::default());
    id.listen(heard.clone());
    assert_eq!(id.recheck().await.unwrap(), 0, "no directory: no re-check");
    let directory = Arc::new(FakeDirectory::default());
    id.recheck_with(directory.clone());

    let ana = id
        .exchange("fake:ana:ana@example.com", &device(None))
        .await
        .unwrap();
    let bo1 = id
        .exchange("fake:bo:bo@example.com", &device(None))
        .await
        .unwrap();
    let bo2 = id
        .exchange("fake:bo:bo@example.com", &device(None))
        .await
        .unwrap();
    let age = |minutes: i32| {
        let pool = db.pool.clone();
        async move {
            sqlx::query(
                "UPDATE identity.sessions SET idp_checked_at = now() - make_interval(mins => $1)",
            )
            .bind(minutes)
            .execute(&pool)
            .await
            .unwrap();
        }
    };

    assert_eq!(id.recheck().await.unwrap(), 0);
    assert!(directory.asked().is_empty(), "checked at sign-in: not due");

    // Ten minutes on, Bo is turned off.
    age(10).await;
    directory.turn_off("bo");
    assert_eq!(id.recheck().await.unwrap(), 2);
    let mut asked = directory.asked();
    asked.sort();
    assert_eq!(asked, ["ana", "bo"], "each account once");
    for token in [&bo1.token, &bo2.token] {
        assert_eq!(id.resolve(token).await, Err(Error::AccountDisabled));
    }
    id.resolve(&ana.token).await.unwrap();
    let ended = heard.take_ended();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].1, SessionEnd::AccountDisabled);
    let mut gone = ended[0].0.clone();
    gone.sort();
    let mut bos = vec![bo1.session_id, bo2.session_id];
    bos.sort();
    assert_eq!(gone, bos);

    // Ana was found active: not asked again until her next turn.
    assert_eq!(id.recheck().await.unwrap(), 0);
    assert_eq!(directory.asked().len(), 2);

    // The identity server is down: nobody is signed out, Ana is asked
    // again next time.
    age(10).await;
    directory.turn_off("ana");
    directory.set_down(true);
    assert_eq!(id.recheck().await.unwrap(), 0);
    id.resolve(&ana.token).await.unwrap();
    directory.set_down(false);
    assert_eq!(id.recheck().await.unwrap(), 1);
    assert_eq!(id.resolve(&ana.token).await, Err(Error::AccountDisabled));
    db.drop().await;
}

#[tokio::test]
async fn server_admins_follow_the_token_then_the_re_check() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity_of_fake_issuer();
    let directory = Arc::new(FakeDirectory::default());
    id.recheck_with(directory.clone());
    let age = || {
        let pool = db.pool.clone();
        async move {
            sqlx::query(
                "UPDATE identity.sessions SET idp_checked_at = now() - make_interval(mins => 10)",
            )
            .execute(&pool)
            .await
            .unwrap();
        }
    };

    // The token's roles count at sign-in, first and later.
    let ada = id
        .exchange("fake:ada:ada@example.com:kizuna_admin", &device(None))
        .await
        .unwrap();
    let bo = id
        .exchange("fake:bo:bo@example.com", &device(None))
        .await
        .unwrap();
    let (ada_id, bo_id) = (
        uuid::Uuid::parse_str(&ada.principal.id).unwrap(),
        uuid::Uuid::parse_str(&bo.principal.id).unwrap(),
    );
    assert!(id.is_server_admin(ada_id).await.unwrap());
    assert!(!id.is_server_admin(bo_id).await.unwrap());
    id.exchange("fake:bo:bo@example.com:kizuna_admin", &device(None))
        .await
        .unwrap();
    assert!(
        id.is_server_admin(bo_id).await.unwrap(),
        "a later sign-in updates it"
    );

    // The re-check follows the identity server: Ada's role is taken away,
    // Bo keeps his.
    directory.set_admin("bo", true);
    age().await;
    id.recheck().await.unwrap();
    assert!(!id.is_server_admin(ada_id).await.unwrap());
    assert!(id.is_server_admin(bo_id).await.unwrap());

    // The identity server is down: nothing changes.
    directory.set_admin("bo", false);
    directory.set_down(true);
    age().await;
    id.recheck().await.unwrap();
    assert!(id.is_server_admin(bo_id).await.unwrap());
    directory.set_down(false);
    id.recheck().await.unwrap();
    assert!(!id.is_server_admin(bo_id).await.unwrap());

    // Another issuer's flag doesn't count.
    let other = db.identity();
    assert!(!other.is_server_admin(bo_id).await.unwrap());
    db.drop().await;
}

/// A profile changes field by field in one statement, the rest kept; the
/// table's limits hold even past the contract; nobody isn't changed.
#[tokio::test]
async fn a_profile_changes_field_by_field() {
    use kizuna_contract_identity::profiles::ProfileChange;
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let a = id
        .exchange("fake:a:ana@example.com", &device(None))
        .await
        .unwrap();
    let a_id = uuid::Uuid::parse_str(&a.principal.id).unwrap();
    let change = ProfileChange {
        pronouns: Some(Some("she/her".into())),
        timezone: Some(Some("Asia/Taipei".into())),
        picture_colour: Some(Some(15)),
        ..ProfileChange::default()
    };
    let now = store
        .update_profile(a_id, &change)
        .await
        .unwrap()
        .unwrap()
        .profile;
    assert_eq!(
        (
            now.pronouns.as_str(),
            now.timezone.as_str(),
            now.picture_colour
        ),
        ("she/her", "Asia/Taipei", Some(15))
    );
    let name = now.display_name.clone();
    let later = store
        .update_profile(
            a_id,
            &ProfileChange {
                display_name: Some("Ana K".into()),
                pronouns: Some(None),
                picture_colour: Some(None),
                ..ProfileChange::default()
            },
        )
        .await
        .unwrap()
        .unwrap()
        .profile;
    assert_ne!(later.display_name, name);
    assert_eq!(
        (
            later.display_name.as_str(),
            later.pronouns.as_str(),
            later.timezone.as_str(),
            later.picture_colour
        ),
        ("Ana K", "", "Asia/Taipei", None)
    );
    assert_eq!(store.profiles(&[a_id]).await.unwrap(), vec![later]);
    // The table refuses what the contract would have.
    let too_long = ProfileChange {
        title: Some(Some("x".repeat(65))),
        ..ProfileChange::default()
    };
    assert!(store.update_profile(a_id, &too_long).await.is_err());
    assert_eq!(
        store
            .update_profile(uuid::Uuid::now_v7(), &change)
            .await
            .unwrap(),
        None
    );
    db.drop().await;
}
