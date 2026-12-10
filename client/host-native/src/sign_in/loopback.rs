//! The loopback port the browser comes back to (RFC 8252 §7.3): each
//! request read and answered with a short Kizuna page, until the callback
//! for this sign-in arrives.
//!
//! Any local process can connect to the port. One that connects and sends
//! nothing (or dribbles) gets [`REQUEST_BUDGET`] in all, and the cancel
//! flag and the deadline are looked at every [`READ_TICK`] while it reads,
//! so idle connections can't hold the sign-in up for long, nor keep Cancel
//! from working.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use kizuna_client_core::sign_in::{CALLBACK_PATH, SignInError, parse_query};

use super::{Callback, Pending};

/// The most one connection gets to send its request line and headers.
const REQUEST_BUDGET: Duration = Duration::from_secs(1);

/// How often a read that is waiting looks at the cancel flag and the deadline.
const READ_TICK: Duration = Duration::from_millis(100);

/// The most of a request that is read.
const REQUEST_MAX: usize = 8 * 1024;

impl Pending {
    pub(super) fn wait_for_browser(
        &self,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Callback, SignInError> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| SignInError::Unreachable(format!("loopback ({e})")))?;
        loop {
            stop_if_asked(cancel, deadline)?;
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(callback) = self.answer(stream, cancel, deadline)? {
                        return Ok(callback);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(READ_TICK);
                }
                Err(e) => return Err(SignInError::Unreachable(format!("loopback ({e})"))),
            }
        }
    }

    /// Reads one request; answers it. `Some` when it was the callback for
    /// this sign-in (anything else, like a favicon, gets 404; a request
    /// that doesn't come in time gets nothing).
    fn answer(
        &self,
        mut stream: TcpStream,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Option<Callback>, SignInError> {
        let Some(head) = read_head(&mut stream, cancel, deadline)? else {
            return Ok(None);
        };
        let line = head.lines().next().unwrap_or_default();
        let target = line.split_whitespace().nth(1).unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        if !line.starts_with("GET ") || path != CALLBACK_PATH {
            let _ = respond(&mut stream, "404 Not Found", &page(Page::NotFound));
            return Ok(None);
        }
        let params = parse_query(query);
        let get = |key: &str| {
            params
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        // Another sign-in's answer (an old tab): not ours.
        if !self.secrets.state_matches(get("state").as_deref()) {
            let _ = respond(&mut stream, "400 Bad Request", &page(Page::Stale));
            return Ok(None);
        }
        let callback = match (get("code"), get("error")) {
            (Some(code), None) if !code.is_empty() => Callback::Code(code),
            (_, error) => Callback::Error {
                error: error.unwrap_or_else(|| "no_code".to_owned()),
                description: get("error_description").unwrap_or_default(),
            },
        };
        let shown = match &callback {
            Callback::Code(_) => Page::SignedIn,
            Callback::Error { error, .. } if error == "access_denied" => Page::Cancelled,
            Callback::Error { .. } => Page::Failed,
        };
        let _ = respond(&mut stream, "200 OK", &page(shown));
        Ok(Some(callback))
    }
}

/// Stops when the person cancelled, or the browser took too long.
fn stop_if_asked(cancel: &AtomicBool, deadline: Instant) -> Result<(), SignInError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(SignInError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(SignInError::Expired);
    }
    Ok(())
}

/// The request line and headers (up to the blank line, at most
/// [`REQUEST_MAX`]), read within [`REQUEST_BUDGET`]; `None` if they don't
/// come in time or the connection fails. Stops for the cancel flag and the
/// deadline while it waits.
fn read_head(
    stream: &mut TcpStream,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<Option<String>, SignInError> {
    let budget = Instant::now() + REQUEST_BUDGET;
    if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(READ_TICK)).is_err() {
        return Ok(None);
    }
    let mut head = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        stop_if_asked(cancel, deadline)?;
        if Instant::now() >= budget || head.len() >= REQUEST_MAX {
            return Ok(None);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(None),
            Ok(n) => {
                head.extend_from_slice(chunk.get(..n).unwrap_or_default());
                if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
                    head.truncate(end);
                    return Ok(String::from_utf8(head).ok());
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Ok(None),
        }
    }
}

// ── The page the browser shows ───────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum Page {
    SignedIn,
    Cancelled,
    Failed,
    Stale,
    NotFound,
}

/// A small page in Kizuna's colours, light or dark like the system. No
/// scripts, nothing loaded from anywhere.
fn page(which: Page) -> String {
    let (title, body) = match which {
        Page::SignedIn => (
            "You're signed in to Kizuna",
            "You can close this tab and go back to Kizuna.",
        ),
        Page::Cancelled => (
            "Sign-in cancelled",
            "Nothing changed. Go back to Kizuna to try again.",
        ),
        Page::Failed => (
            "Couldn't sign you in",
            "Go back to Kizuna: it says what happened and what to do.",
        ),
        Page::Stale => (
            "This sign-in link is out of date",
            "Go back to Kizuna and start signing in again.",
        ),
        Page::NotFound => ("Not found", "Go back to Kizuna."),
    };
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>
:root{{color-scheme:light dark;--bg:#f7f7f8;--card:#fff;--text:#17171c;--muted:#5d5d6b;--accent:#5b5bd6}}
@media (prefers-color-scheme:dark){{:root{{--bg:#111113;--card:#1b1b1f;--text:#ededf0;--muted:#a0a0ab;--accent:#8d8df0}}}}
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--text);font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}}
main{{background:var(--card);padding:40px 48px;border-radius:16px;max-width:420px;text-align:center;box-shadow:0 1px 3px rgba(0,0,0,.08)}}
.mark{{font-weight:700;letter-spacing:.02em;color:var(--accent);margin-bottom:12px}}
h1{{font-size:22px;margin:0 0 8px}}p{{margin:0;color:var(--muted)}}
</style></head><body><main><div class="mark">Kizuna</div><h1>{title}</h1><p>{body}</p></main></body></html>"#
    )
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}
