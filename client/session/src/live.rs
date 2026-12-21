//! A real server (slices 2.3, 3.1): starting on it with the session kept
//! in the vault, the HTTP calls made beside the connection, and signing in
//! and out (the engine decides; this runs what it asks). Tests start a
//! session standing in for one here too (`init_as_server`).

use std::sync::Arc;

use gpui::{App, Context, Entity, Task};
use kizuna_client_core::backend::invites::{self, InviteErrorCode, InvitePreview};
use kizuna_client_core::invite_preview::PreviewFailure;
use kizuna_client_core::sign_in::{ApiFailure, ErrorCode, Principal};
use kizuna_client_core::vault::{StoredSession, Vault};
use kizuna_client_engine::{Intent, Mode};
use kizuna_client_host_native::LiveBackend;
use kizuna_client_host_native::prefs::Prefs;

use crate::{Host, LocalStores, Session, log_warn, start};

/// Starts the app's session on the server at `base_url` (`http(s)://…`),
/// connecting now. `prefs` holds what this device keeps of the person
/// ([`Prefs::account`]), wiped when the session ends; `local`, their local
/// database (`None`: the outbox in memory only, nothing opened from), the
/// signed-in person's opened before the first poll (O5).
///
/// # Errors
/// `base_url` is not a server address, or the connection can't start.
pub fn init_live(
    base_url: &str,
    vault: Arc<dyn Vault>,
    prefs: Option<Prefs>,
    local: Option<Arc<dyn LocalStores>>,
    cx: &mut App,
) -> Result<Entity<Session>, String> {
    let base_url = base_url.trim_end_matches('/').to_owned();
    // Before connecting: the first Hello is already signed in.
    let loaded = vault.load(&base_url);
    // Nobody signed in here, for sure (not a vault that can't be read
    // now): nothing of anyone's at this server stays on this device (O5).
    if matches!(loaded, Ok(None))
        && let Some(local) = &local
        && let Err(e) = local.wipe_server(&base_url)
    {
        log_warn(&format!("wiping the local databases: {e}"));
    }
    let account = loaded.unwrap_or_else(|e| {
        log_warn(&format!(
            "the saved session can't be read ({e}); signed out"
        ));
        None
    });
    let token = account.as_ref().map(|a| a.token.clone());
    let live = LiveBackend::start_with(&base_url, kizuna_build_info::RELEASE, token.clone())?;
    let host = Host {
        base_url: Some(base_url.clone()),
        vault: Some(vault),
        prefs,
        identity_host: None,
        local,
    };
    let session = start(Box::new(live), Mode::Live { account }, host, cx);
    find_identity_host(&session, base_url.clone(), cx);
    if let Some(token) = token {
        refresh_principal(&session, base_url, token, cx);
    }
    Ok(session)
}

/// Starts a session on `backend` standing in for a real server, signed in
/// as a test person (tests of what live sessions do; never the app).
#[cfg(feature = "test-support")]
pub fn init_as_server(
    backend: Box<dyn kizuna_client_core::backend::Backend>,
    cx: &mut App,
) -> Entity<Session> {
    // A closed port: anything that would reach it fails at once.
    init_as_server_at(backend, "http://127.0.0.1:9", cx)
}

/// [`init_as_server`], the test person's local database in `local` (what
/// an earlier run kept, O5).
#[cfg(feature = "test-support")]
pub fn init_as_server_keeping(
    backend: Box<dyn kizuna_client_core::backend::Backend>,
    local: Arc<dyn LocalStores>,
    cx: &mut App,
) -> Entity<Session> {
    start_as_server(backend, "http://127.0.0.1:9", Some(local), cx)
}

/// [`init_as_server`], with HTTP calls (the invite preview) going to
/// `base_url` (a test's own little server).
#[cfg(feature = "test-support")]
pub fn init_as_server_at(
    backend: Box<dyn kizuna_client_core::backend::Backend>,
    base_url: &str,
    cx: &mut App,
) -> Entity<Session> {
    start_as_server(backend, base_url, None, cx)
}

/// The test person, signed in on `backend`, HTTP calls to `base_url`.
#[cfg(feature = "test-support")]
fn start_as_server(
    backend: Box<dyn kizuna_client_core::backend::Backend>,
    base_url: &str,
    local: Option<Arc<dyn LocalStores>>,
    cx: &mut App,
) -> Entity<Session> {
    let account = StoredSession {
        token: "test".into(),
        session_id: "test-session".into(),
        device_id: "test-device".into(),
        principal: Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            username_confirmed: true,
            display_name: "Ada".into(),
        },
    };
    let host = Host {
        base_url: Some(base_url.to_owned()),
        local,
        ..Host::default()
    };
    start(
        backend,
        Mode::Live {
            account: Some(account),
        },
        host,
        cx,
    )
}

/// Where this server's people sign in (`GET /v1/identity/sign-in-config`),
/// for screens that send people there.
fn find_identity_host(session: &Entity<Session>, base_url: String, cx: &mut App) {
    let session = session.downgrade();
    cx.spawn(async move |cx| {
        let answer = cx
            .background_executor()
            .spawn(async move { kizuna_client_host_native::sign_in::sign_in_config(&base_url) })
            .await;
        let Ok(config) = answer else { return };
        let _ = session.update(cx, |s, cx| {
            s.host.identity_host = Some(kizuna_client_core::sign_in::host_of(&config.issuer));
            cx.notify();
        });
    })
    .detach();
}

/// Who the kept session is, fresh from the server (`GET /v1/identity/me`):
/// the username may have been chosen on another device since. An ended
/// session is the gateway's to report (`SignedOut`); this only updates.
fn refresh_principal(session: &Entity<Session>, base_url: String, token: String, cx: &mut App) {
    let session = session.downgrade();
    cx.spawn(async move |cx| {
        let asked = token.clone();
        let answer = cx
            .background_executor()
            .spawn(async move { kizuna_client_host_native::sign_in::me(&base_url, &asked) })
            .await;
        let Ok(principal) = answer else { return };
        let _ = session.update(cx, |s, cx| {
            if s.engine.account().is_some_and(|a| a.token == token) {
                s.update_principal(principal, cx);
            }
        });
    })
    .detach();
}

impl Session {
    /// Where people sign in to this server (live, once known).
    #[must_use]
    pub fn identity_host(&self) -> Option<&str> {
        self.host.identity_host.as_deref()
    }

    /// The server's address (live).
    #[must_use]
    pub fn base_url(&self) -> Option<&str> {
        self.host.base_url.as_deref()
    }

    /// This device's id at the server, from an earlier sign-in.
    #[must_use]
    pub fn device_id(&self) -> Option<String> {
        let (vault, base) = (self.host.vault.as_ref()?, self.host.base_url.as_deref()?);
        vault.device(base)
    }

    /// Signed in (the browser flow, `kizuna_client_host_native::sign_in`,
    /// finished): keeps `account` in the keychain and reconnects as it,
    /// with their local database (O5; whoever's was open before is wiped).
    ///
    /// # Errors
    /// It couldn't be kept (the app stays signed in until it quits).
    pub fn sign_in_as(
        &mut self,
        account: StoredSession,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.keep_failed = None;
        self.handle(Intent::SignedIn { account }, cx);
        // Only a sign-in the vault couldn't keep leaves the next launch
        // signed out (a changed name that couldn't be kept leaves the
        // session that was).
        self.unkept = self.keep_failed.is_some();
        self.wipe_local(cx);
        self.open_local(cx);
        self.keep_failed.take().map_or(Ok(()), Err)
    }

    /// The person changed (their username confirmed): kept too.
    pub fn update_principal(&mut self, principal: Principal, cx: &mut Context<Self>) {
        self.handle(Intent::PrincipalChanged { principal }, cx);
    }

    /// Signs out here (forgets the session and this device's state for the
    /// person, and reconnects signed out) and ends it at the server in the
    /// background.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.handle(Intent::SignOut, cx);
    }

    /// What invite `input` (a link or a code) leads to, asked of the server
    /// without a session, off the UI thread. Not live (the simulation): an
    /// `Unavailable` failure; the mock screens have their own invites.
    pub fn preview_invite(
        &self,
        input: impl Into<String>,
        cx: &App,
    ) -> Task<Result<InvitePreview, PreviewFailure>> {
        let input = input.into();
        match self.host.base_url.clone().filter(|_| self.engine.is_live()) {
            Some(base) => cx.background_executor().spawn(async move {
                kizuna_client_host_native::invite_preview::preview_invite(&base, &input)
            }),
            None => Task::ready(Err(PreviewFailure {
                code: Some(InviteErrorCode::Unavailable),
                message: "Invites work with a server. Connect to one first.".to_owned(),
            })),
        }
    }

    /// Keeps `username` as the signed-in person's, for good (`POST /v1/identity/username`,
    /// the username step after a new account's first sign-in), off the UI thread. The answer
    /// is who they are now; [`Session::update_principal`] keeps it. Not live, or nobody
    /// signed in: an `Unauthenticated` failure (there is no one to name).
    pub fn confirm_username(
        &self,
        username: impl Into<String>,
        cx: &App,
    ) -> Task<Result<Principal, ApiFailure>> {
        let username = username.into();
        let base = self.host.base_url.clone().filter(|_| self.engine.is_live());
        let token = self.engine.account().map(|a| a.token.clone());
        match (base, token) {
            (Some(base), Some(token)) => cx.background_executor().spawn(async move {
                kizuna_client_host_native::sign_in::confirm_username(&base, &token, &username)
            }),
            _ => Task::ready(Err(ApiFailure {
                code: Some(ErrorCode::Unauthenticated),
                message: "Sign in to choose your username.".to_owned(),
            })),
        }
    }

    /// The link people share for invite `code` on this server (live).
    #[must_use]
    pub fn invite_link(&self, code: &str) -> Option<String> {
        let base = self
            .host
            .base_url
            .as_deref()
            .filter(|_| self.engine.is_live())?;
        Some(invites::invite_link(base, code))
    }
}
