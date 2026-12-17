//! The gateway over a real socket: the router, the upgrade, the handshake
//! and the session. The helpers live here; the tests, by topic, below.

mod admin;
mod alerts;
mod audit;
mod audit_live;
mod basics;
mod channel_access;
mod channel_settings;
mod conformance;
mod dms;
mod drafts;
mod edits;
mod files;
mod group_dms;
mod in_flight;
mod inbox;
mod invitees;
mod joining;
mod leave;
mod mentions;
mod messages;
mod moderation;
mod overview;
mod permissions;
mod pins;
mod preferences;
mod presence;
mod privacy;
mod profiles;
mod rail;
mod reactions;
mod replies;
mod resume;
mod roles;
mod send_keys;
mod sign_in;
mod switcher;
mod threads;
mod typing;
mod unread;
mod workspaces;

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_config::GatewayConfig;
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Command, Device, ErrorCode, Heartbeat, Reply, WS_PATH};
use kizuna_health::Monitor;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use super::*;

type Client =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn config() -> GatewayConfig {
    GatewayConfig {
        max_sessions: 100,
        ip_connects_per_minute: 600,
        ip_connect_burst: 100,
        ip_max_sessions: 100,
        client_ip_header: None,
    }
}

struct Node {
    url: String,
    shutdown: kizuna_kernel::Shutdown,
    gateway: Gateway,
}

/// Serves the real router on a spare port.
async fn serve_with(min: &str, config: GatewayConfig, timing: Option<(u64, u64)>) -> Node {
    let mut state = AppState::basic(Monitor::new(Vec::new(), Duration::from_secs(1)));
    let mut gateway = Gateway::new(policy(min), &config);
    if let Some((beat, idle)) = timing {
        gateway = gateway.with_timing(Duration::from_millis(beat), Duration::from_millis(idle));
    }
    state.gateway = gateway.clone();
    let shutdown = state.shutdown.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}{WS_PATH}", listener.local_addr().unwrap());
    let app = crate::http::router(state).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(axum::serve(listener, app).into_future());
    Node {
        url,
        shutdown,
        gateway,
    }
}

async fn serve(min: &str) -> Node {
    serve_with(min, config(), None).await
}

async fn connect(url: &str) -> Client {
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

async fn send(ws: &mut Client, f: &Frame) {
    ws.send(WsMessage::Binary(encode(f).into())).await.unwrap();
}

/// A signed-out app's hello.
async fn send_hello(ws: &mut Client, v: u32, version: &str) {
    send_hello_as(ws, v, version, b"").await;
}

async fn send_hello_as(ws: &mut Client, v: u32, version: &str, token: &[u8]) {
    let mut f = frame(Body::Hello(Hello {
        client_version: version.to_owned(),
        device: Some(Device {
            platform: "macos".into(),
            os_version: "26.2".into(),
            channel: "dev".into(),
        }),
        session_token: token.to_vec(),
        ..Hello::default()
    }));
    f.v = v;
    send(ws, &f).await;
}

fn signed_out(bodies: &[Body]) -> Option<SignedOutReason> {
    bodies.iter().find_map(|b| match b {
        Body::Control(Control {
            action: Some(control::Action::SignedOut(s)),
        }) => Some(s.reason()),
        _ => None,
    })
}

/// A node with a real database (`KIZUNA_TEST_DATABASE_URL`, as the
/// identity module's tests) and the fake identity server; `None`
/// without that variable.
struct DbNode {
    url: String,
    identity: kizuna_module_identity::Identity,
    gateway: Gateway,
    /// The node's workspaces (for loops a test runs by hand).
    workspaces: crate::workspaces::Workspaces,
    pool: sqlx::PgPool,
    admin: sqlx::postgres::PgConnectOptions,
    name: String,
    /// With a real SpiceDB ([`DbNode::start_with_spicedb`]): its
    /// access, whose relay the test runs, and what keeps it alive.
    authz: Option<(
        kizuna_module_access::Access,
        kizuna_contract_authz::testing::TestSpiceDb,
        kizuna_kernel::Kernel,
    )>,
}

impl DbNode {
    async fn start() -> Option<Self> {
        Self::start_with(false, false, None).await
    }

    /// As [`DbNode::start`], with permissions answered by a real
    /// SpiceDB (`spicedb serve-testing`); `None` without one.
    async fn start_with_spicedb() -> Option<Self> {
        Self::start_with(true, false, None).await
    }

    /// As [`DbNode::start_with_spicedb`], sealing messages with
    /// data keys under an in-memory KEK (OpenBao's stand-in).
    async fn start_for_messages() -> Option<Self> {
        Self::start_with(true, true, None).await
    }

    /// As [`DbNode::start_for_messages`], with the heartbeat and idle
    /// timeout (ms) set.
    async fn start_for_messages_beating(beat: u64, idle: u64) -> Option<Self> {
        Self::start_with(true, true, Some((beat, idle))).await
    }

    async fn start_with(real_authz: bool, keys: bool, timing: Option<(u64, u64)>) -> Option<Self> {
        use sqlx::{ConnectOptions as _, Executor as _};
        let Ok(url) = std::env::var("KIZUNA_TEST_DATABASE_URL") else {
            eprintln!("KIZUNA_TEST_DATABASE_URL not set: skipping");
            return None;
        };
        let spicedb = if real_authz {
            Some(kizuna_contract_authz::testing::TestSpiceDb::start().await?)
        } else {
            None
        };
        let admin: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let name = format!("kizuna_test_{}", uuid::Uuid::now_v7().simple());
        let mut conn = admin.connect().await.unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await
            .unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_with(admin.clone().database(&name))
            .await
            .unwrap();
        kizuna_module_identity::migrate(&pool).await.unwrap();
        kizuna_module_access::migrate(&pool).await.unwrap();
        kizuna_module_directory::migrate(&pool).await.unwrap();
        kizuna_module_conversation::migrate(&pool).await.unwrap();
        kizuna_module_crypto::migrate(&pool).await.unwrap();
        kizuna_module_messaging::migrate(&pool).await.unwrap();
        kizuna_module_readstate::migrate(&pool).await.unwrap();
        kizuna_module_media::migrate(&pool).await.unwrap();
        kizuna_module_compliance::migrate(&pool).await.unwrap();
        kizuna_module_infra::migrate(&pool).await.unwrap();
        kizuna_module_audit::migrate(&pool).await.unwrap();
        kizuna_module_jobs::migrate(&pool).await.unwrap();
        let identity = kizuna_module_identity::Identity::new(
            pool.clone(),
            std::sync::Arc::new(kizuna_module_identity::FakeVerifier),
            kizuna_module_identity::Settings {
                issuer: kizuna_module_identity::FakeVerifier::ISSUER.into(),
                client_id: "test".into(),
            },
        );
        let mut state = AppState::basic(Monitor::new(Vec::new(), Duration::from_secs(1)));
        state.identity = identity.clone();
        let authz = match spicedb {
            Some(spicedb) => {
                let kernel = kizuna_kernel::Kernel::start();
                let clients = kizuna_contract_authz::Clients::new(
                    spicedb.channel(),
                    kizuna_contract_authz::Bearer::new("gateway").unwrap(),
                );
                let breaker = kernel.breaker(
                    "spicedb",
                    kizuna_kernel::BreakerConfig {
                        failures_to_open: 1_000,
                        ..kizuna_kernel::BreakerConfig::default()
                    },
                );
                let client = kizuna_module_access::SpiceDb::new(clients, breaker);
                client.write_schema().await.unwrap();
                let access = kizuna_module_access::Access::new(
                    pool.clone(),
                    client,
                    kizuna_module_access::CacheConfig::default(),
                );
                access.seed().await.unwrap();
                Some((access, spicedb, kernel))
            }
            None => None,
        };
        let access = authz.as_ref().map_or_else(
            || crate::authz::access_without_spicedb(pool.clone()),
            |(access, _, _)| access.clone(),
        );
        state.workspaces = crate::workspaces::Workspaces::new(
            pool.clone(),
            identity.clone(),
            access,
            kizuna_config::DirectoryConfig {
                workspace_creation: kizuna_config::WorkspaceCreation::Admins,
                data_region: "main".into(),
                discover: kizuna_config::DiscoverConfig::default(),
            },
        )
        .with_keys(keys.then(|| {
            kizuna_module_crypto::Keys::new(
                pool.clone(),
                std::sync::Arc::new(kizuna_module_crypto::testing::FakeKek::new()),
                kizuna_module_crypto::KeyCacheConfig::default(),
            )
        }))
        .with_files(Some(crate::workspaces::Files::new(
            kizuna_module_media::Blobs::in_memory(),
            std::sync::Arc::new(kizuna_module_media::scan::NoScanner),
            4,
        )));
        if let Some((beat, idle)) = timing {
            state.gateway = Gateway::new(policy("0.1.0"), &config())
                .with_timing(Duration::from_millis(beat), Duration::from_millis(idle));
        }
        let gateway = state.gateway.clone();
        let workspaces = state.workspaces.clone();
        gateway.hear(&identity, state.workspaces.audit().clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}{WS_PATH}", listener.local_addr().unwrap());
        let app = crate::http::router(state).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(axum::serve(listener, app).into_future());
        Some(Self {
            url,
            identity,
            gateway,
            workspaces,
            pool,
            admin,
            name,
            authz,
        })
    }

    /// Runs the relay until SpiceDB has every committed change.
    async fn relay_all(&self) {
        let (access, _, _) = self.authz.as_ref().expect("a node with SpiceDB");
        let mut relay = access.relay();
        for _ in 0..200 {
            relay.run_once().await.unwrap();
            if access.status().await.unwrap().pending == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the relay didn't finish");
    }

    async fn sign_in(&self, who: &str, device: &str) -> kizuna_module_identity::NewSession {
        self.sign_in_with(&format!("fake:{who}:{who}@example.com"), device)
            .await
    }

    /// Signs in as a server admin (the `kizuna_admin` role).
    async fn sign_in_admin(&self, who: &str, device: &str) -> kizuna_module_identity::NewSession {
        self.sign_in_with(
            &format!("fake:{who}:{who}@example.com:kizuna_admin"),
            device,
        )
        .await
    }

    async fn sign_in_with(&self, token: &str, device: &str) -> kizuna_module_identity::NewSession {
        let mut info = kizuna_contract_identity_device();
        info.name = device.to_owned();
        self.identity.exchange(token, &info).await.unwrap()
    }

    /// A connection signed in with `token`, past its `Welcome`.
    async fn open_as(&self, token: &str) -> (Client, Welcome) {
        let mut ws = connect(&self.url).await;
        send_hello_as(&mut ws, PROTOCOL, "0.1.0", token.as_bytes()).await;
        match next(&mut ws).await {
            Some(Body::Welcome(w)) => (ws, w),
            other => panic!("welcome, got {other:?}"),
        }
    }

    async fn stop(self) {
        use sqlx::{ConnectOptions as _, Executor as _};
        self.pool.close().await;
        let mut conn = self.admin.connect().await.unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .unwrap();
    }
}

/// `owner` (on `owner_ws`) makes a Team; the person on `joiner_ws` joins
/// it by invite (req ids 9001 and 9002). The workspace, as made.
async fn team_of_two(
    node: &DbNode,
    owner: uuid::Uuid,
    owner_ws: &mut Client,
    joiner_ws: &mut Client,
) -> kizuna_contract_directory::Workspace {
    use kizuna_contract_directory::{self as directory, Message as _};
    send(
        owner_ws,
        &identity_command(
            9001,
            directory::CREATE_WORKSPACE,
            directory::CreateWorkspace {
                name: "Studio".into(),
                kind: directory::Kind::Team.into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = next_reply(owner_ws).await.result else {
        panic!("the workspace")
    };
    let made = directory::Workspace::decode(any.value.as_slice()).unwrap();
    node.relay_all().await;
    kizuna_module_directory::Directory::new(node.pool.clone())
        .create_invite(&kizuna_module_directory::NewInvite {
            code: "8XK2PQ7M4D9R",
            workspace: uuid::Uuid::from_slice(&made.id).unwrap(),
            by: owner,
            expires_in_s: Some(3_600),
            max_uses: Some(5),
        })
        .await
        .unwrap()
        .expect("made");
    send(
        joiner_ws,
        &identity_command(
            9002,
            directory::ACCEPT_INVITE,
            directory::AcceptInvite {
                code: "8XK2PQ7M4D9R".into(),
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        next_reply(joiner_ws).await.result,
        Some(reply::Result::Ok(_))
    ));
    node.relay_all().await;
    made
}

fn identity_command(req_id: u64, kind: &str, payload: Vec<u8>) -> Frame {
    frame(Body::Command(Command {
        req_id,
        r#type: kind.to_owned(),
        payload,
        ..Command::default()
    }))
}

/// The next event, skipping heartbeats.
async fn next_event(ws: &mut Client) -> kizuna_contract_envelope::Event {
    loop {
        match next(ws).await {
            Some(Body::Event(e)) => return e,
            Some(Body::Heartbeat(_)) => {}
            other => panic!("event, got {other:?}"),
        }
    }
}

/// A reply and an event, in whichever order they come.
async fn reply_and_event(ws: &mut Client) -> (Reply, kizuna_contract_envelope::Event) {
    let (mut reply, mut event) = (None, None);
    while reply.is_none() || event.is_none() {
        match next(ws).await {
            Some(Body::Reply(r)) => reply = Some(r),
            Some(Body::Event(e)) => event = Some(e),
            Some(Body::Heartbeat(_)) => {}
            other => panic!("a reply and an event, got {other:?}"),
        }
    }
    (reply.unwrap(), event.unwrap())
}

fn kizuna_contract_identity_device() -> kizuna_contract_identity::DeviceInfo {
    kizuna_contract_identity::DeviceInfo {
        name: "Test Mac".into(),
        platform: kizuna_contract_identity::Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    }
}

/// Hello, and the `Welcome`.
async fn open(url: &str) -> (Client, Welcome) {
    let mut ws = connect(url).await;
    send_hello(&mut ws, PROTOCOL, "0.1.0").await;
    match next(&mut ws).await {
        Some(Body::Welcome(w)) => (ws, w),
        other => panic!("welcome, got {other:?}"),
    }
}

/// The next frame's body; `None` once closed. Security activity pushes
/// (`audit.event_recorded`, slice 3.5) come whenever their write lands, so
/// they're skipped here; [`next_any`] keeps them.
async fn next(ws: &mut Client) -> Option<Body> {
    loop {
        let body = next_any(ws).await?;
        if let Body::Event(e) = &body
            && e.r#type == kizuna_contract_audit::EVENT_RECORDED
        {
            continue;
        }
        return Some(body);
    }
}

/// The next frame's body, every push included; `None` once closed.
async fn next_any(ws: &mut Client) -> Option<Body> {
    while let Some(Ok(msg)) = ws.next().await {
        if let WsMessage::Binary(b) = msg {
            return decode(&b).unwrap().body;
        }
    }
    None
}

/// The next reply, skipping heartbeats.
async fn next_reply(ws: &mut Client) -> Reply {
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return r,
            Some(Body::Heartbeat(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

/// The next reply, past events.
async fn reply_past_events(ws: &mut Client) -> Reply {
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return r,
            Some(Body::Heartbeat(_) | Body::Event(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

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

/// The next reply, and the events that came before it (the channel's
/// events may overtake the sender's reply).
async fn reply_keeping_events(ws: &mut Client) -> (Reply, Vec<kizuna_contract_envelope::Event>) {
    let mut events = Vec::new();
    loop {
        match next(ws).await {
            Some(Body::Reply(r)) => return (r, events),
            Some(Body::Event(e)) => events.push(e),
            Some(Body::Heartbeat(_)) => {}
            other => panic!("reply, got {other:?}"),
        }
    }
}

/// The next event of `kind`, from `early` (taken out) or past others.
async fn next_of_or(
    ws: &mut Client,
    early: &mut Vec<kizuna_contract_envelope::Event>,
    kind: &str,
) -> kizuna_contract_envelope::Event {
    if let Some(i) = early.iter().position(|e| e.r#type == kind) {
        return early.remove(i);
    }
    next_of(ws, kind).await
}

/// Every frame until the close, and the close code.
async fn rest(ws: &mut Client) -> (Vec<Body>, Option<CloseCode>) {
    let mut bodies = Vec::new();
    while let Some(Ok(msg)) = ws.next().await {
        match msg {
            WsMessage::Binary(b) => bodies.extend(decode(&b).unwrap().body),
            WsMessage::Close(c) => return (bodies, c.map(|c| c.code)),
            _ => {}
        }
    }
    (bodies, None)
}

fn command(req_id: u64, kind: &str) -> Frame {
    frame(Body::Command(Command {
        req_id,
        r#type: kind.to_owned(),
        ..Command::default()
    }))
}

async fn eventually(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}
