//! The render form (C31) as plain Rust: plain bodies (`plain`), formatted
//! ones built line by line as the protocol reads the wire's blocks
//! (`blocks`), the bound and hostile input (`bounds`), and bodies of only
//! emoji (`emoji`), and formatted bodies as written (`formatted`). The
//! wire's side is the protocol's tests.

mod blocks;
mod bounds;
mod emoji;
mod formatted;
mod plain;

use std::sync::Arc;

use super::*;

/// Unformatted text.
fn text(t: &str) -> Span {
    marked(t, |_| {})
}

/// The marks `f` sets.
fn with(f: impl FnOnce(&mut Marks)) -> Marks {
    let mut marks = Marks::default();
    f(&mut marks);
    marks
}

/// Text with the marks `f` sets.
fn marked(t: &str, f: impl FnOnce(&mut Marks)) -> Span {
    Span::Text {
        text: t.into(),
        marks: with(f),
    }
}

/// Text linking to `url`.
fn link(t: &str, url: &str) -> Span {
    marked(t, |m| m.link = Some(url.into()))
}

/// The blocks of plain `text`.
fn plain_blocks(text: &str) -> Vec<Block> {
    Body::plain(text).form().blocks().to_vec()
}

/// A form built by `write`.
fn built(write: impl FnOnce(&mut Builder)) -> BodyForm {
    let mut builder = Builder::new();
    write(&mut builder);
    builder.finish()
}

/// Every character the form shows, in order: its spans' text and its code.
fn shown(form: &BodyForm) -> String {
    let mut out = String::new();
    for block in form.blocks() {
        if let Block::Code { text, .. } = block {
            out.push_str(text);
        }
        for span in block.lines().iter().flatten() {
            if let Span::Text { text, .. } = span {
                out.push_str(text);
            }
        }
    }
    out
}

#[test]
fn a_body_shares_its_form_and_crosses_threads() {
    fn plain_data<T: Send + Sync + 'static>() {}
    plain_data::<Body>();
    plain_data::<BodyForm>();
    plain_data::<Builder>();

    let body = Body::plain("hi <!here>");
    let copy = body.clone();
    assert!(
        Arc::ptr_eq(&body.shared_form(), &copy.shared_form()),
        "a copy of the message is the same form, not a second parse"
    );
    assert_eq!(Body::from("hi <!here>"), body);
    assert_eq!(Body::from(String::from("hi <!here>")), body);
    assert_eq!(
        body.text(),
        "hi <!here>",
        "the server's words, tokens and all"
    );

    let form = body.shared_form();
    let mentions = std::thread::spawn(move || form.mentions().count())
        .join()
        .unwrap();
    assert_eq!(mentions, 1);
}

#[test]
fn a_built_body_keeps_the_servers_text() {
    let mut builder = Builder::new();
    builder.text("Ship ", &Marks::default());
    builder.text("it", &with(|m| m.bold = true));
    let body = builder.body("Ship it");
    assert_eq!(body.text(), "Ship it");
    assert_eq!(
        body.form().blocks(),
        [Block::Paragraph(vec![
            text("Ship "),
            marked("it", |m| m.bold = true)
        ])]
    );
    assert_ne!(body, Body::plain("Ship it"), "the same words, formatted");
}
