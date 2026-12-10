//! Bodies (C31): the engine keeps the render form a message came with. It
//! parses nothing: the form it hands out is the very one the backend
//! handed over (read where the frame was decoded, the socket thread on
//! the desktop), and an edit's new version brings its own.

use std::sync::Arc;

use kizuna_client_core::backend::Push;
use kizuna_client_core::backend::body::{Body, Builder, Line, Marks};

use super::opened;
use crate::support::*;

/// A quote of `text` in bold, as the protocol builds a formatted body.
fn quoted(text: &str) -> Body {
    let mut builder = Builder::new();
    builder.line(Line::Quote);
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    builder.text(text, &bold);
    builder.body(text)
}

/// The body of #general's last message.
fn last_body(e: &Engine) -> Body {
    e.messages()
        .get(ch("general"))
        .last()
        .and_then(ChatMessage::body)
        .cloned()
        .expect("a message with words")
}

#[test]
fn the_form_a_message_came_with_is_the_one_kept() {
    let (mut e, script) = opened();
    let body = quoted("ship it");
    let mut posted = message("general", 4, id("mei"));
    posted.kind = MessageKind::Text(body.clone());
    script.say(Event::Pushed(Push::MessagePosted(
        Box::new(posted.clone()),
        None,
    )));
    e.poll(at(2));
    let kept = last_body(&e);
    assert!(
        Arc::ptr_eq(&kept.shared_form(), &body.shared_form()),
        "the form handed over, not a second parse"
    );
    assert_eq!(kept, body);

    // An edit is a new version of the message, with its own form.
    let now = quoted("ship it now");
    let mut edited = posted;
    edited.kind = MessageKind::Text(now.clone());
    edited.edited_at_ms = Some(3);
    script.say(Event::Pushed(Push::MessageEdited(Box::new(edited))));
    e.poll(at(3));
    let kept = last_body(&e);
    assert!(Arc::ptr_eq(&kept.shared_form(), &now.shared_form()));
    assert_eq!(kept.text(), "ship it now");
}
