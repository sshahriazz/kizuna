//! One loopback process playing Kizuna's server and its identity server, over plain HTTP
//! (ported from host-native's sign-in tests, written without their dev-dependencies), and the
//! browser coming back to the app's loopback port.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use kizuna_client_core::sign_in::parse_query;

/// The session token the fake's exchange hands out.
pub const TOKEN: &str = "kzs_test";

/// How the fake answers Kizuna's exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exchange {
    /// A session for "Polash".
    SignedIn,
    /// The server is down (`503`, no error body): trying again can work.
    Down,
}

/// The fake: its address, and the nonce its token endpoint signs into the ID token (set once
/// the browser's link is known).
pub struct Fake {
    pub base: String,
    nonce: Arc<Mutex<String>>,
}

impl Fake {
    /// The fake, its sign-in page its own (`{base}/authorize`).
    pub fn start(exchange: Exchange) -> Self {
        Self::with_sign_in_page(exchange, None)
    }

    /// The fake, saying its sign-in page is at `page` (else its own).
    pub fn with_sign_in_page(exchange: Exchange, page: Option<&str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let nonce = Arc::new(Mutex::new(String::new()));
        let (me, signed) = (base.clone(), Arc::clone(&nonce));
        let page = page.map_or_else(|| format!("{base}/authorize"), str::to_owned);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let nonce = signed.lock().unwrap().clone();
                answer(stream, |method, path, _| {
                    route(&me, &page, &nonce, exchange, method, path)
                });
            }
        });
        Self { base, nonce }
    }

    /// The browser opened `link`: the token endpoint will sign its nonce.
    pub fn opened(&self, link: &str) {
        *self.nonce.lock().unwrap() = param(link, "nonce");
    }
}

fn route(
    base: &str,
    page: &str,
    nonce: &str,
    exchange: Exchange,
    method: &str,
    path: &str,
) -> (u16, String) {
    match (method, path) {
        ("GET", "/readyz") => (
            200,
            r#"{"schema":1,"server_version":"test","overall":"ready","checks":[]}"#.to_owned(),
        ),
        ("GET", p) if p.ends_with("/sign-in-config") => (
            200,
            format!(
                r#"{{"schema":1,"issuer":"{base}","client_id":"desktop","scopes":["openid","profile"]}}"#
            ),
        ),
        ("GET", "/.well-known/openid-configuration") => (
            200,
            format!(
                r#"{{"issuer":"{base}","authorization_endpoint":"{page}","token_endpoint":"{base}/token"}}"#
            ),
        ),
        ("POST", "/token") => (
            200,
            format!(r#"{{"id_token":"{}","access_token":"a"}}"#, id_token(nonce)),
        ),
        ("POST", p) if p.ends_with("/exchange") => match exchange {
            Exchange::SignedIn => (
                200,
                format!(
                    r#"{{"schema":1,"session_token":"{TOKEN}","session_id":"s1","device_id":"d1","principal":{{"id":"p1","username":"polash","username_confirmed":true,"display_name":"Polash"}},"created":false}}"#
                ),
            ),
            Exchange::Down => (503, String::new()),
        },
        _ => (404, "{}".to_owned()),
    }
}

/// Reads one request from `stream` and writes what `route` answers (given the method, the
/// path without its query, and the body).
pub fn answer(mut stream: TcpStream, route: impl Fn(&str, &str, &str) -> (u16, String)) {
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
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let path = target.split('?').next().unwrap_or("");
    let (status, answer) = route(method, path, &String::from_utf8_lossy(&body));
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
}

/// An unsigned ID token carrying `nonce` (its signature is the server's to check).
fn id_token(nonce: &str) -> String {
    let payload = format!(r#"{{"iss":"x","sub":"1","nonce":"{nonce}"}}"#);
    format!(
        "eyJhbGciOiJSUzI1NiJ9.{}.c2ln",
        base64url(payload.as_bytes())
    )
}

/// Base64url without padding (RFC 4648 §5).
pub fn base64url(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]));
        }
    }
    out
}

/// `key`'s value in `url`'s query.
pub fn param(url: &str, key: &str) -> String {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    parse_query(query)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// The browser coming back from the identity server to the app's loopback port (`link`: the
/// link the app opened): `GET {redirect_uri}?code=…&state=…`, answered with the app's page.
pub fn come_back(link: &str) -> std::thread::JoinHandle<u16> {
    let (redirect, state) = (param(link, "redirect_uri"), param(link, "state"));
    std::thread::spawn(move || {
        let rest = redirect.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "GET /{path}?code=c0de&state={state} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    })
}
