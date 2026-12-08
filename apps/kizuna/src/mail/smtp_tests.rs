//! The SMTP mailer against a small SMTP server in the test (no Mailpit
//! needed): what goes over the wire, and that a refusal is reported
//! without the address.

use kizuna_config::{Secret, SmtpConfig, SmtpTls};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;

use super::*;

/// A one-connection SMTP server; keeps the message's DATA. With `refuse`,
/// it turns the recipient down, naming it, as relays do.
async fn sink(refuse: bool) -> (u16, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        write.write_all(b"220 sink ESMTP\r\n").await.unwrap();
        let (mut data, mut in_data) = (String::new(), false);
        while let Ok(Some(line)) = lines.next_line().await {
            if in_data {
                if line == "." {
                    in_data = false;
                    write.write_all(b"250 2.0.0 queued\r\n").await.unwrap();
                } else {
                    data.push_str(&line);
                    data.push('\n');
                }
                continue;
            }
            let upper = line.to_ascii_uppercase();
            let reply: &[u8] = if upper.starts_with("EHLO") {
                b"250-sink\r\n250 8BITMIME\r\n"
            } else if upper.starts_with("RCPT") && refuse {
                b"550 5.1.1 <ada@example.org> no such person\r\n"
            } else if upper.starts_with("DATA") {
                in_data = true;
                b"354 go on\r\n"
            } else if upper.starts_with("QUIT") {
                let _ = write.write_all(b"221 bye\r\n").await;
                break;
            } else {
                b"250 ok\r\n"
            };
            if write.write_all(reply).await.is_err() {
                break;
            }
        }
        data
    });
    (port, task)
}

fn config(port: u16) -> SmtpConfig {
    SmtpConfig {
        host: "127.0.0.1".into(),
        port,
        tls: SmtpTls::None,
        credentials: None,
        from: "Kizuna <noreply@example.org>".into(),
        public_url: "https://kizuna.example.org".into(),
        link_key: Secret::new("k".repeat(32)),
    }
}

fn mail() -> Outgoing {
    Outgoing {
        to: "ada@example.org".into(),
        subject: "Kizuna: 1 mention".into(),
        text: "Hi Ada,\n\nBo mentioned you in #general (Studio).\n".into(),
        unsubscribe: Some("https://kizuna.example.org/v1/email/unsubscribe?t=ab12".into()),
        message_id: Some("digest.0123abcd".into()),
    }
}

#[tokio::test]
async fn a_mail_goes_over_smtp_with_its_unsubscribe_headers() {
    let (port, got) = sink(false).await;
    Smtp::new(&config(port))
        .unwrap()
        .send(&mail())
        .await
        .unwrap();
    let data = got.await.unwrap();
    for want in [
        "From: Kizuna <noreply@example.org>",
        "To: ada@example.org",
        "Subject: Kizuna: 1 mention",
        "<https://kizuna.example.org/v1/email/unsubscribe?t=ab12>",
        "List-Unsubscribe-Post: List-Unsubscribe=One-Click",
        "Content-Type: text/plain; charset=utf-8",
        "Message-ID: <digest.0123abcd@example.org>",
        "Bo mentioned you in #general (Studio).",
    ] {
        assert!(data.contains(want), "{want} missing from:\n{data}");
    }
}

#[tokio::test]
async fn a_refused_mail_is_an_error_without_the_address() {
    let (port, _got) = sink(true).await;
    let err = Smtp::new(&config(port))
        .unwrap()
        .send(&mail())
        .await
        .unwrap_err();
    assert!(err.starts_with("SMTP refused"), "{err}");
    assert!(!err.contains("ada@"), "{err}");
    // Nothing listening: an error, not a hang.
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    assert!(
        Smtp::new(&config(port))
            .unwrap()
            .send(&mail())
            .await
            .is_err()
    );
}

#[test]
fn bad_addresses_never_become_a_message() {
    let from: Mailbox = "Kizuna <noreply@example.org>".parse().unwrap();
    for to in ["", "ada", "ada@example.org\r\nBcc: x@example.org"] {
        let bad = Outgoing {
            to: to.into(),
            ..mail()
        };
        assert!(message(&from, &bad).is_err(), "{to:?}");
    }
    assert!(message(&from, &mail()).is_ok());
}
