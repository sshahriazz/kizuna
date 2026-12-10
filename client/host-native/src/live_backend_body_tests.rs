//! C31 against a scripted gateway: message bodies are read on the socket
//! thread. Their render forms are in the hand-over before the app polls,
//! and the app's poll takes those very forms: the app's thread (the main
//! thread on the desktop) never parses a body.

use std::time::Duration;

use kizuna_client_core::backend::body::{Block, Marks, Span};
use kizuna_client_core::backend::{Body as Words, Push};
use kizuna_contract_envelope::{Body, Event as WireEvent, Message as _};
use kizuna_contract_messaging::{self as messaging, BlockKind, RichText, formatting};

use super::test_gateway::{accept, admit, connected, gateway, ok, read_command, until, write};
use super::*;
use crate::clock::at_now;

/// Message `seq` posted with `body`, pushed.
fn posted(seq: u8, body: messaging::Body) -> Body {
    let payload = messaging::MessagePosted {
        message: Some(messaging::ChatMessage {
            channel_id: vec![4; 16],
            id: vec![seq; 16],
            seq: u64::from(seq),
            author_id: vec![9; 16],
            kind: messaging::MessageKind::Default.into(),
            body: Some(body),
            created_at_ms: 1,
            ..messaging::ChatMessage::default()
        }),
        quoted: None,
    };
    Body::Event(WireEvent {
        session_seq: u64::from(seq),
        r#type: messaging::MESSAGE_POSTED.to_owned(),
        payload: payload.encode_to_vec(),
        ..WireEvent::default()
    })
}

/// A body of one `kind` line holding `text` run through `f`.
fn one_line(kind: BlockKind, text: &str, f: impl FnOnce(&mut messaging::Run)) -> messaging::Body {
    messaging::Body {
        text: text.into(),
        rich: Some(RichText {
            blocks: vec![formatting::block(kind, vec![formatting::run(text, f)])],
        }),
    }
}

/// The bodies of the messages posted in `events`, in order.
fn bodies(events: &[Event]) -> Vec<Words> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Pushed(Push::MessagePosted(m, _)) => m.body().cloned(),
            _ => None,
        })
        .collect()
}

/// Waits until the socket thread has handed over the answer to `id`, so
/// everything the server wrote before it is in.
async fn handed_over(handover: &Handover, id: CommandId) {
    let wait = async {
        while !handover.holds_answer(id) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("the answer is handed over");
}

#[tokio::test]
async fn bodies_are_read_on_the_socket_thread() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let handover = backend.handover.clone();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;

    let ping = backend.send(Command::Ping, at_now());
    assert_eq!(read_command(&mut ws).await.req_id, ping);
    let quote = one_line(BlockKind::Quote, "ship it", |r| r.bold = true);
    let hostile = one_line(BlockKind::Paragraph, "click", |r| {
        r.link = "javascript:alert(1)".into();
    });
    write(&mut ws, posted(1, quote)).await;
    write(&mut ws, posted(2, hostile)).await;
    write(&mut ws, ok(ping)).await;
    handed_over(&handover, ping).await;

    // Read there, before the app's thread took anything: formatted, and
    // the link no server writes shown as the text it is.
    let read = bodies(&handover.held());
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let forms: Vec<Vec<Block>> = read.iter().map(|b| b.form().blocks().to_vec()).collect();
    assert_eq!(
        forms,
        [
            vec![Block::Quote(vec![vec![Span::Text {
                text: "ship it".into(),
                marks: bold,
            }]])],
            vec![Block::Paragraph(vec![Span::Text {
                text: "click".into(),
                marks: Marks::default(),
            }])],
        ]
    );

    // The app's poll takes the very forms made there: nothing is parsed
    // again on its thread.
    let taken = bodies(&backend.poll(at_now()));
    assert_eq!(taken.len(), read.len());
    for (there, here) in read.iter().zip(&taken) {
        assert!(Arc::ptr_eq(&there.shared_form(), &here.shared_form()));
    }
}
