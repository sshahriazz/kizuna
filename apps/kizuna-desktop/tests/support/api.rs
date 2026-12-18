//! Kizuna's server's HTTP side on a loopback port, as far as onboarding asks it (S19): keeping
//! a username (`POST /v1/identity/username`) and previewing an invite
//! (`GET /v1/invites/{code}`). It answers what the test says and keeps what it was asked.

use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::oidc::answer;

/// An answer: its status and JSON body.
pub type Answer = (u16, String);

/// The fake: its address, and every request (method, path, body) in order.
pub struct Api {
    pub base: String,
    asked: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl Api {
    /// The fake, answering each request with `route(method, path, body)`.
    pub fn start(route: impl Fn(&str, &str, &str) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                answer(stream, |method, path, body| {
                    keep.lock().unwrap().push((
                        method.to_owned(),
                        path.to_owned(),
                        body.to_owned(),
                    ));
                    route(method, path, body)
                });
            }
        });
        Self { base, asked }
    }

    /// The requests to `path`, their bodies in order.
    pub fn bodies(&self, path: &str) -> Vec<String> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p, _)| p == path)
            .map(|(_, _, body)| body.clone())
            .collect()
    }
}

/// The username kept: who `username` is now, confirmed.
pub fn kept(username: &str) -> Answer {
    (
        200,
        format!(
            r#"{{"id":"00000000-0000-7000-8000-000000000001","username":"{username}","username_confirmed":true,"display_name":"Ada"}}"#
        ),
    )
}

/// A refusal with the identity contract's `code` and `message`.
pub fn refused(status: u16, code: &str, message: &str) -> Answer {
    (
        status,
        format!(r#"{{"code":"{code}","message":"{message}"}}"#),
    )
}

/// The preview of invite `code` to "Tea Circle" (a community of 42, from Mei), expiring at
/// `expires_at_ms`.
pub fn preview(code: &str, expires_at_ms: i64) -> Answer {
    (
        200,
        format!(
            r#"{{"code":"{code}","workspace_name":"Tea Circle","workspace_kind":"community","member_count":42,"inviter":"Mei","expires_at_ms":{expires_at_ms},"problem":null}}"#
        ),
    )
}
