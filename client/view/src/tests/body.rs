//! The render form (C31) follows the crate's rules: plain `Send` data
//! with roles, not theme values, held with the message, never parsed
//! again by a model.

use std::sync::Arc;

use kizuna_client_core::backend::{ChatMessage, MessageKind};

use super::id;
use crate::body::{Block, Body, BodyForm, Marker, Marks, Mention, Span};

fn plain<T: Send + Sync + 'static>() {}

#[test]
fn the_form_is_plain_send_data() {
    plain::<Body>();
    plain::<BodyForm>();
    plain::<Block>();
    plain::<Span>();
    plain::<Marks>();
    plain::<Marker>();
    plain::<Mention>();
    // And it really goes: read here, drawn from another thread.
    let form = Body::plain("on it <!here>").shared_form();
    let mentions = std::thread::spawn(move || form.mentions().count())
        .join()
        .unwrap();
    assert_eq!(mentions, 1);
}

#[test]
fn a_model_holds_the_messages_form_not_a_parse() {
    let body = Body::plain("notes at https://kizuna.app/notes");
    let message = ChatMessage::new(
        id("general"),
        id("m1"),
        1,
        id("mei"),
        MessageKind::Text(body.clone()),
        1,
    );
    let copy = message.clone();
    let held = copy.body().map(Body::shared_form).unwrap();
    assert!(
        Arc::ptr_eq(&held, &body.shared_form()),
        "every copy shares the one form"
    );
    // The same words read again make an equal form, but another one:
    // reading is the protocol's, once.
    let again = Body::plain(body.text());
    assert_eq!(again, body);
    assert!(!Arc::ptr_eq(&again.shared_form(), &held));
}
