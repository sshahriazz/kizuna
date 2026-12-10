//! Plain bodies: lines, the server's mention tokens, links written in
//! text.

use super::*;
use crate::backend::{ChannelId, Id, PersonId, RoleId};

const ADA: &str = "01934f2a-7c10-7d3e-9abc-001122334455";
const DESIGN: &str = "0193aaaa-0000-7000-8000-000000000001";
const LAUNCH: &str = "0193bbbb-0000-7000-8000-000000000002";

fn ada() -> PersonId {
    Id::parse(ADA).unwrap()
}

fn person(id: PersonId) -> Span {
    Span::Mention(Mention::Person(id))
}

#[test]
fn lines_are_paragraphs() {
    assert_eq!(
        plain_blocks("hi\n\nthere"),
        [
            Block::Paragraph(vec![text("hi")]),
            Block::Paragraph(vec![]),
            Block::Paragraph(vec![text("there")]),
        ]
    );
    assert!(Body::plain("").form().is_empty(), "files only: no words");
    assert!(!Body::plain("hi").form().is_cut());
}

#[test]
fn the_servers_tokens_are_mentions_by_id() {
    let role: RoleId = Id::parse(DESIGN).unwrap();
    let channel: ChannelId = Id::parse(LAUNCH).unwrap();
    let body = Body::plain(format!(
        "Over to you, <@{ADA}> and <@&{DESIGN}> in <#{LAUNCH}>: <!here> <!channel> <!everyone>"
    ));
    assert_eq!(
        body.form().blocks(),
        [Block::Paragraph(vec![
            text("Over to you, "),
            person(ada()),
            text(" and "),
            Span::Mention(Mention::Role(role)),
            text(" in "),
            Span::Mention(Mention::Channel(channel)),
            text(": "),
            Span::Mention(Mention::Here),
            text(" "),
            Span::Mention(Mention::Everyone),
            text(" "),
            Span::Mention(Mention::Everyone),
        ])]
    );
    assert_eq!(
        body.form().mentions().copied().collect::<Vec<_>>(),
        [
            Mention::Person(ada()),
            Mention::Role(role),
            Mention::Channel(channel),
            Mention::Here,
            Mention::Everyone,
            Mention::Everyone,
        ]
    );
    // Either case is the same id.
    assert_eq!(
        plain_blocks(&format!("<@{}>", ADA.to_uppercase())),
        [Block::Paragraph(vec![person(ada())])]
    );
}

#[test]
fn what_only_looks_like_a_token_stays_text() {
    let nil = "00000000-0000-0000-0000-000000000000";
    let unhyphenated = ADA.replace('-', "");
    for written in [
        "<@nope>".to_owned(),
        format!("<@{ADA}"),
        format!("<@{nil}>"),
        format!("<@{unhyphenated}>"),
        format!("<@ {ADA}>"),
        "<@&>".to_owned(),
        "<!nobody>".to_owned(),
        "a < b > c".to_owned(),
        "<>".to_owned(),
        "<".repeat(5_000),
    ] {
        assert_eq!(
            plain_blocks(&written),
            [Block::Paragraph(vec![text(&written)])],
            "{written}"
        );
    }
    // A `<` inside starts again there, as the server reads it.
    assert_eq!(
        plain_blocks(&format!("<<@{ADA}> <a<@{ADA}>")),
        [Block::Paragraph(vec![
            text("<"),
            person(ada()),
            text(" <a"),
            person(ada()),
        ])]
    );
}

#[test]
fn links_written_in_text_are_links_as_the_server_finds_them() {
    assert_eq!(
        plain_blocks("See https://kizuna.app/notes."),
        [Block::Paragraph(vec![
            text("See "),
            link("https://kizuna.app/notes", "https://kizuna.app/notes"),
            text("."),
        ])]
    );
    assert_eq!(
        plain_blocks("(http://a.example/x) and https://b.example\nnext"),
        [
            Block::Paragraph(vec![
                text("("),
                link("http://a.example/x", "http://a.example/x"),
                text(") and "),
                link("https://b.example", "https://b.example"),
            ]),
            Block::Paragraph(vec![text("next")]),
        ]
    );
    // Too short, or not a link the server would card.
    for not in [
        "http://a",
        "https://",
        "HTTPS://KIZUNA.APP",
        "ftp://kizuna.app",
        "mailto:ada@kizuna.app",
        "kizuna.app",
        "javascript:alert(1)",
    ] {
        assert_eq!(
            plain_blocks(not),
            [Block::Paragraph(vec![text(not)])],
            "{not}"
        );
    }
    // Beside a token: the token is a mention, not part of the link.
    assert_eq!(
        plain_blocks(&format!("https://kizuna.app<@{ADA}>")),
        [Block::Paragraph(vec![
            link("https://kizuna.app", "https://kizuna.app"),
            person(ada()),
        ])]
    );
    // Too long to be a link: text.
    let long = format!("https://kizuna.app/{}", "x".repeat(3_000));
    assert_eq!(plain_blocks(&long), [Block::Paragraph(vec![text(&long)])]);
}
