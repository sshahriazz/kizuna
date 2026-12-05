//! An invite before signing in (slice 4.2): `GET /v1/invites/{code}` on
//! the server, no session (contract: `kizuna_contract_directory::invites`).
//! Blocking; run it off the UI thread.

use kizuna_contract_directory::invites::{
    InviteError, InviteErrorCode, InvitePreview, Parsed, parse, preview_url,
};

/// Why there's no preview: safe to show as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFailure {
    /// `None`: the server didn't answer, or not in a way understood.
    pub code: Option<InviteErrorCode>,
    pub message: String,
}

impl PreviewFailure {
    fn unreachable() -> Self {
        Self {
            code: None,
            message: "Couldn't reach the server. Check your connection and try again.".to_owned(),
        }
    }
}

/// What invite `input` (a link or a code) leads to, at the server at
/// `base_url`.
///
/// # Errors
/// `Invalid` before asking when `input` isn't a whole code; `Unknown`,
/// `RateLimited`, `Unavailable` from the server; `code: None` when it
/// didn't answer.
pub fn preview_invite(base_url: &str, input: &str) -> Result<InvitePreview, PreviewFailure> {
    let code = match parse(input) {
        Parsed::Code(code) => code,
        Parsed::Incomplete(why) | Parsed::Wrong(why) => {
            return Err(PreviewFailure {
                code: Some(InviteErrorCode::Invalid),
                message: why.to_owned(),
            });
        }
    };
    let mut response = crate::sign_in::agent()
        .get(&preview_url(base_url, &code))
        .call()
        .map_err(|_| PreviewFailure::unreachable())?;
    if response.status().is_success() {
        return response
            .body_mut()
            .read_json::<InvitePreview>()
            .map_err(|_| PreviewFailure::unreachable());
    }
    match response.body_mut().read_json::<InviteError>() {
        Ok(e) => Err(PreviewFailure {
            code: Some(e.code),
            message: e.message,
        }),
        Err(_) => Err(PreviewFailure::unreachable()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;

    use kizuna_contract_directory::invites::Problem;

    use super::*;

    /// A server that answers one request with `status` and `body`, and
    /// tells the path it was asked for.
    fn one_answer(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            line.split_whitespace().nth(1).unwrap().to_owned()
        });
        (base, served)
    }

    #[test]
    fn a_link_is_looked_up_by_its_code() {
        let (base, served) = one_answer(
            200,
            r#"{"code":"8XK2PQ7M4D9R","workspace_name":"Garden","workspace_kind":"team","member_count":4,"inviter":"Ada","expires_at_ms":null,"problem":"expired"}"#,
        );
        let p = preview_invite(&base, "https://x.example/invite/8xk2-pq7m-4d9r").unwrap();
        assert_eq!(served.join().unwrap(), "/v1/invites/8XK2PQ7M4D9R");
        assert_eq!(
            (p.workspace_name.as_str(), p.member_count, p.problem),
            ("Garden", 4, Some(Problem::Expired))
        );
    }

    #[test]
    fn the_server_s_no_is_shown_as_it_says() {
        let (base, served) = one_answer(
            404,
            r#"{"code":"unknown","message":"There's no invite with that code."}"#,
        );
        assert_eq!(
            preview_invite(&base, "8XK2-PQ7M-4D9R"),
            Err(PreviewFailure {
                code: Some(InviteErrorCode::Unknown),
                message: "There's no invite with that code.".into()
            })
        );
        served.join().unwrap();
        // Not a code: not asked.
        assert_eq!(
            preview_invite("http://127.0.0.1:9", "8XK2")
                .unwrap_err()
                .code,
            Some(InviteErrorCode::Invalid)
        );
        assert_eq!(
            preview_invite("http://127.0.0.1:9", "8XK2-PQ7M-4D9R")
                .unwrap_err()
                .code,
            None
        );
    }
}
