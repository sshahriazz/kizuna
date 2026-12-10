#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kizuna_client_core::sign_in::{CALLBACK_PATH, parse_query};
use kizuna_client_engine::sign_in::challenge;
use kizuna_contract_identity::{Platform, Principal, SCHEMA_VERSION, SignedIn};

use super::*;

/// What the fake answers: (method, path, body) → (status, body).
type Routes = Arc<dyn Fn(&str, &str, &str) -> (u16, String) + Send + Sync>;

/// One process playing Kizuna's server and the identity server, over plain
/// HTTP on a loopback port; it records what it was sent.
struct Fake {
    base: String,
    seen: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl Fake {
    fn start(routes: Routes) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                let mut parts = line.split_whitespace();
                let (method, target) = (parts.next().unwrap(), parts.next().unwrap());
                let path = target.split('?').next().unwrap();
                log.lock()
                    .unwrap()
                    .push((method.to_owned(), path.to_owned(), body.clone()));
                let (status, answer) = routes(method, path, &body);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        Self { base, seen }
    }

    fn body_of(&self, path: &str) -> String {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .find(|(_, p, _)| p == path)
            .map(|(_, _, b)| b.clone())
            .unwrap_or_default()
    }
}

fn signed_in() -> SignedIn {
    SignedIn {
        schema: SCHEMA_VERSION,
        session_token: "kzs_test".into(),
        session_id: "s1".into(),
        device_id: "d1".into(),
        principal: Principal {
            id: "p1".into(),
            username: "polash".into(),
            username_confirmed: false,
            display_name: "Polash".into(),
        },
        created: true,
    }
}

/// An unsigned ID token carrying `nonce` (its signature is the server's to
/// check).
fn id_token(nonce: &str) -> String {
    let payload = serde_json::json!({"iss": "x", "sub": "1", "nonce": nonce});
    format!(
        "eyJhbGciOiJSUzI1NiJ9.{}.c2ln",
        URL_SAFE_NO_PAD.encode(payload.to_string())
    )
}

/// The fake, answering every step; `nonce` is what its token endpoint
/// puts in the ID token (set once the link is known); `exchange` answers
/// Kizuna's exchange.
fn world(nonce: Arc<Mutex<String>>, exchange: (u16, String)) -> Fake {
    let base = Arc::new(Mutex::new(String::new()));
    let me = base.clone();
    let fake = Fake::start(Arc::new(move |method, path, _body| {
        let base = me.lock().unwrap().clone();
        match (method, path) {
            ("GET", SIGN_IN_CONFIG_PATH) => (
                200,
                serde_json::json!({"schema": 1, "issuer": base, "client_id": "desktop",
                                   "scopes": ["openid", "profile"]})
                .to_string(),
            ),
            ("GET", "/.well-known/openid-configuration") => (
                200,
                serde_json::json!({"issuer": base, "authorization_endpoint": format!("{base}/authorize"),
                                   "token_endpoint": format!("{base}/token")})
                .to_string(),
            ),
            ("POST", "/token") => (
                200,
                serde_json::json!({"id_token": id_token(&nonce.lock().unwrap()), "access_token": "a"})
                    .to_string(),
            ),
            ("POST", EXCHANGE_PATH) => exchange.clone(),
            _ => (404, "{}".to_owned()),
        }
    }));
    *base.lock().unwrap() = fake.base.clone();
    fake
}

fn param(url: &str, key: &str) -> String {
    let query = url.split_once('?').unwrap().1;
    parse_query(query)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// The browser coming back: GET on the loopback redirect.
fn browse(url: &str) -> (u16, String) {
    let mut response = agent().get(url).call().unwrap();
    let status = response.status().as_u16();
    (status, response.body_mut().read_to_string().unwrap())
}

fn device() -> DeviceInfo {
    DeviceInfo {
        name: "Test Mac".into(),
        platform: Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    }
}

fn ok_exchange() -> (u16, String) {
    (200, serde_json::to_string(&signed_in()).unwrap())
}

#[test]
fn a_sign_in_goes_through_the_browser_and_comes_back_with_a_session() {
    let nonce = Arc::new(Mutex::new(String::new()));
    let fake = world(nonce.clone(), ok_exchange());
    let pending = start(&fake.base, Flow::SignIn).unwrap();
    let url = pending.url().to_owned();
    assert!(
        url.starts_with(&format!("{}/authorize?", fake.base)),
        "{url}"
    );
    assert_eq!(param(&url, "code_challenge_method"), "S256");
    assert_eq!(param(&url, "response_type"), "code");
    assert_eq!(param(&url, "scope"), "openid profile");
    assert_eq!(param(&url, "prompt"), "");
    let redirect = param(&url, "redirect_uri");
    assert!(redirect.starts_with("http://127.0.0.1:") && redirect.ends_with(CALLBACK_PATH));
    *nonce.lock().unwrap() = param(&url, "nonce");

    let state = param(&url, "state");
    let browser = std::thread::spawn(move || {
        let host = redirect.trim_end_matches(CALLBACK_PATH).to_owned();
        // Noise first: a favicon, and an old tab's answer.
        assert_eq!(browse(&format!("{host}/favicon.ico")).0, 404);
        let stale = browse(&format!("{redirect}?code=old&state=other"));
        assert_eq!(stale.0, 400);
        let done = browse(&format!("{redirect}?code=c0de&state={state}"));
        assert_eq!(done.0, 200);
        assert!(done.1.contains("You're signed in to Kizuna"));
        assert!(!done.1.to_lowercase().contains("zitadel"));
    });
    let session = pending.finish(&AtomicBool::new(false), device()).unwrap();
    browser.join().unwrap();
    assert_eq!(session, signed_in());

    // The verifier sent matches the challenge in the link, with the code.
    let form = parse_query(&fake.body_of("/token"));
    let get = |k: &str| form.iter().find(|(key, _)| key == k).unwrap().1.clone();
    assert_eq!(
        challenge(&get("code_verifier")),
        param(&url, "code_challenge")
    );
    assert_eq!(
        (get("code").as_str(), get("grant_type").as_str()),
        ("c0de", "authorization_code")
    );
    let exchanged: ExchangeRequest = serde_json::from_str(&fake.body_of(EXCHANGE_PATH)).unwrap();
    assert_eq!(exchanged.id_token, id_token(&nonce.lock().unwrap()));
}

fn finish_with(
    exchange: (u16, String),
    nonce_override: Option<&str>,
    answer: impl FnOnce(&str, &str) -> String + Send + 'static,
) -> Result<SignedIn, SignInError> {
    let nonce = Arc::new(Mutex::new(String::new()));
    let fake = world(nonce.clone(), exchange);
    let pending = start(&fake.base, Flow::CreateAccount).unwrap();
    let url = pending.url().to_owned();
    assert_eq!(param(&url, "prompt"), "create");
    *nonce.lock().unwrap() = nonce_override.map_or_else(|| param(&url, "nonce"), str::to_owned);
    let (redirect, state) = (param(&url, "redirect_uri"), param(&url, "state"));
    let browser = std::thread::spawn(move || browse(&answer(&redirect, &state)));
    let result = pending.finish(&AtomicBool::new(false), device());
    browser.join().unwrap();
    result
}

#[test]
fn saying_no_in_the_browser_cancels() {
    let result = finish_with(ok_exchange(), None, |redirect, state| {
        format!("{redirect}?error=access_denied&state={state}")
    });
    assert_eq!(result, Err(SignInError::Cancelled));
}

#[test]
fn a_token_for_another_sign_in_is_refused() {
    let result = finish_with(ok_exchange(), Some("someone-elses"), |redirect, state| {
        format!("{redirect}?code=c&state={state}")
    });
    assert!(matches!(result, Err(SignInError::Refused(_))), "{result:?}");
}

#[test]
fn a_turned_off_account_and_a_down_server_say_so() {
    let disabled = (
        403,
        r#"{"code":"account_disabled","message":"This account is suspended."}"#.to_owned(),
    );
    let result = finish_with(disabled, None, |r, s| format!("{r}?code=c&state={s}"));
    assert_eq!(result, Err(SignInError::Disabled));
    let down = (
        503,
        r#"{"code":"unavailable","message":"Down."}"#.to_owned(),
    );
    let result = finish_with(down, None, |r, s| format!("{r}?code=c&state={s}"));
    assert!(
        matches!(result, Err(SignInError::Unreachable(_))),
        "{result:?}"
    );
}

#[test]
fn cancelling_here_stops_waiting() {
    let fake = world(Arc::new(Mutex::new(String::new())), ok_exchange());
    let pending = start(&fake.base, Flow::SignIn).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let waiting = std::thread::spawn(move || pending.finish(&flag, device()));
    std::thread::sleep(Duration::from_millis(150));
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(waiting.join().unwrap(), Err(SignInError::Cancelled));
}

#[test]
fn no_server_is_unreachable() {
    assert!(matches!(
        start("http://127.0.0.1:9", Flow::SignIn),
        Err(SignInError::Unreachable(_))
    ));
}

/// The app's loopback port (`127.0.0.1:…`) in a sign-in's link.
fn loopback_of(url: &str) -> String {
    let redirect = param(url, "redirect_uri");
    let rest = redirect.trim_start_matches("http://");
    rest.split('/').next().unwrap().to_owned()
}

#[test]
fn idle_connections_dont_hold_the_sign_in() {
    let nonce = Arc::new(Mutex::new(String::new()));
    let fake = world(nonce.clone(), ok_exchange());
    let pending = start(&fake.base, Flow::SignIn).unwrap();
    let url = pending.url().to_owned();
    *nonce.lock().unwrap() = param(&url, "nonce");
    // Two local processes connect first and say nothing, holding their connections open.
    let port = loopback_of(&url);
    let idle: Vec<TcpStream> = (0..2).map(|_| TcpStream::connect(&port).unwrap()).collect();
    let (redirect, state) = (param(&url, "redirect_uri"), param(&url, "state"));
    let browser =
        std::thread::spawn(move || browse(&format!("{redirect}?code=c0de&state={state}")));
    let started = Instant::now();
    let session = pending.finish(&AtomicBool::new(false), device()).unwrap();
    let took = started.elapsed();
    assert_eq!(browser.join().unwrap().0, 200);
    assert_eq!(session, signed_in());
    // Each gets a second at most (it was five each, the browser waiting behind them).
    assert!(took < Duration::from_secs(4), "{took:?}");
    drop(idle);
}

#[test]
fn cancelling_works_while_an_idle_connection_is_read() {
    let fake = world(Arc::new(Mutex::new(String::new())), ok_exchange());
    let pending = start(&fake.base, Flow::SignIn).unwrap();
    let _idle = TcpStream::connect(loopback_of(pending.url())).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let waiting = std::thread::spawn(move || pending.finish(&flag, device()));
    // Reading the idle connection by now.
    std::thread::sleep(Duration::from_millis(250));
    let cancelled = Instant::now();
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(waiting.join().unwrap(), Err(SignInError::Cancelled));
    let took = cancelled.elapsed();
    assert!(took < Duration::from_millis(700), "{took:?}");
}
