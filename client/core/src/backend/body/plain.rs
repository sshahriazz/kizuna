//! A plain body's form: one paragraph per line; the mention tokens the
//! server writes (the contract's `mentions`: `<@id>`, `<@&id>`, `<!here>`,
//! `<!channel>` and `<!everyone>`; and `<#id>`, a channel link, as
//! `formatting` writes it) as mentions; links written in it as links.
//!
//! Read in one pass and no further than the form's bound: what a
//! misbehaving server sends past it is cut (and no link is made from a
//! cut word).

use super::builder::{Builder, Line};
use super::form::{BodyForm, Marks, Mention};
use crate::backend::Id;

/// The form of plain `text`.
pub(super) fn form(text: &str) -> BodyForm {
    let mut builder = Builder::new();
    if text.is_empty() {
        return builder.finish();
    }
    for line in text.split('\n') {
        if builder.is_cut() {
            break;
        }
        builder.line(Line::Paragraph);
        words(&mut builder, line);
    }
    builder.finish()
}

/// `line`'s text and mention tokens, in order. What looks like a token
/// but isn't one stays text.
fn words(builder: &mut Builder, line: &str) {
    let plain = Marks::default();
    // The text not yet written starts at `from`; the next `<` is looked
    // for from `at`.
    let (mut from, mut at) = (0, 0);
    while let Some(open) = find(line, at, |c| c == '<') {
        let inner = open + 1;
        // The token ends at the next `>`; a `<` first means this `<`
        // starts none, and the next may.
        let Some(end) = find(line, inner, |c| c == '<' || c == '>') else {
            break;
        };
        if line.get(end..).is_some_and(|rest| rest.starts_with('<')) {
            at = end;
            continue;
        }
        at = end + 1;
        if let Some(mention) = line.get(inner..end).and_then(token) {
            builder.text(line.get(from..open).unwrap_or_default(), &plain);
            builder.mention(mention);
            from = at;
            if builder.is_cut() {
                return;
            }
        }
    }
    builder.text(line.get(from..).unwrap_or_default(), &plain);
}

/// Where the first character `is` finds in `line` from `at` is (bytes).
fn find(line: &str, at: usize, is: impl Fn(char) -> bool) -> Option<usize> {
    line.get(at..)?.find(is).map(|i| at + i)
}

/// The mention a token's inside (between `<` and `>`) names, if it is one.
fn token(inside: &str) -> Option<Mention> {
    match inside {
        "!here" => Some(Mention::Here),
        "!channel" | "!everyone" => Some(Mention::Everyone),
        _ => {
            if let Some(role) = inside.strip_prefix("@&") {
                return uuid(role).map(Mention::Role);
            }
            if let Some(person) = inside.strip_prefix('@') {
                return uuid(person).map(Mention::Person);
            }
            inside
                .strip_prefix('#')
                .and_then(uuid)
                .map(Mention::Channel)
        }
    }
}

/// A hyphenated UUID, as tokens write them (36 characters, either case);
/// not the nil one.
fn uuid<T>(text: &str) -> Option<Id<T>> {
    if text.len() != 36 {
        return None;
    }
    Id::parse(text).ok()
}
