//! Link cards (slice 11.3): the payloads in
//! `proto/kizuna/messaging/v1/link_cards.proto` (the op table is there),
//! the event's name, the limits, and which links of a body get cards
//! ([`links`]).

use super::generated::{BlockKind, Body, inline};
pub use super::generated::{LinkCard, LinkCards, LinkCardsUpdated};

/// `Event.type`: [`LinkCardsUpdated`], to the channel's subscribers.
pub const LINK_CARDS_UPDATED: &str = "messaging.link_cards_updated";

/// The most cards a message gets: its first links, each once.
pub const LINK_CARDS_MAX: usize = 3;
/// The longest link that gets a card, in bytes.
pub const URL_MAX: usize = 2_048;
/// A card's site name, at most (characters).
pub const SITE_MAX: usize = 100;
/// A card's title, at most (characters).
pub const TITLE_MAX: usize = 200;
/// A card's description, at most (characters).
pub const DESCRIPTION_MAX: usize = 400;

/// `s` on one line (runs of whitespace and control characters become one
/// space, trimmed), at most `max` characters (cut with "…").
#[must_use]
pub fn clip(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max * 4));
    let mut n = 0;
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() || c.is_control() {
            space = n > 0;
            continue;
        }
        if space {
            if n + 1 >= max {
                // Cut at a space: the mark takes its place.
                if n == max {
                    out.pop();
                }
                out.push('…');
                return out;
            }
            out.push(' ');
            n += 1;
            space = false;
        }
        if n + 1 > max {
            out.pop();
            out.push('…');
            return out;
        }
        out.push(c);
        n += 1;
    }
    out
}

/// Characters that end a link written in text when they are its last
/// (sentence punctuation, closing brackets and quotes).
const TRAILING: &[char] = &[
    '.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"', '>', '*', '_',
];

/// The `http`/`https` links written in `text`, in order.
fn bare_links(text: &str, out: &mut Vec<String>) {
    for word in text.split(|c: char| c.is_whitespace() || c == '<' || c == '>') {
        let Some(start) = word.find("https://").or_else(|| word.find("http://")) else {
            continue;
        };
        let link = word[start..].trim_end_matches(TRAILING);
        if link.len() > "https://".len() {
            out.push(link.to_owned());
        }
    }
}

/// Which links of `body` get cards: its `http`/`https` links in order,
/// each once, at most [`LINK_CARDS_MAX`], none longer than [`URL_MAX`].
/// A formatted body's link marks count, and links written in its text;
/// never in code or a spoiler.
#[must_use]
pub fn links(body: &Body) -> Vec<String> {
    let mut found = Vec::new();
    match &body.rich {
        Some(rich) => {
            for block in rich.blocks.iter().filter(|b| b.kind() != BlockKind::Code) {
                for node in block.inlines.iter().filter_map(|i| i.node.as_ref()) {
                    let inline::Node::Run(run) = node else {
                        continue;
                    };
                    if run.code || run.spoiler {
                        continue;
                    }
                    if run.link.starts_with("https://") || run.link.starts_with("http://") {
                        found.push(run.link.clone());
                    } else {
                        bare_links(&run.text, &mut found);
                    }
                }
            }
        }
        None => bare_links(&body.text, &mut found),
    }
    let mut out: Vec<String> = Vec::new();
    for link in found {
        if link.len() <= URL_MAX && !out.contains(&link) {
            out.push(link);
            if out.len() == LINK_CARDS_MAX {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated::{Block, Inline, RichText, Run};

    fn text(t: &str) -> Body {
        Body {
            text: t.into(),
            rich: None,
        }
    }

    #[test]
    fn links_in_text_lose_their_punctuation_and_come_once() {
        let b = text(
            "see https://example.org/a. and (http://example.com/b), again https://example.org/a \
             <https://x.dev/c> ftp://no.example http:// mailto:a@b",
        );
        assert_eq!(
            links(&b),
            [
                "https://example.org/a",
                "http://example.com/b",
                "https://x.dev/c"
            ]
        );
        let many = text("https://a.dev https://b.dev https://c.dev https://d.dev");
        assert_eq!(links(&many).len(), LINK_CARDS_MAX);
        let long = text(&format!("https://a.dev/{}", "x".repeat(URL_MAX)));
        assert!(links(&long).is_empty());
    }

    #[test]
    fn formatted_links_count_but_not_in_code_or_spoilers() {
        let run = |text: &str, link: &str, code: bool, spoiler: bool| Inline {
            node: Some(inline::Node::Run(Run {
                text: text.into(),
                link: link.into(),
                code,
                spoiler,
                ..Run::default()
            })),
        };
        let block = |kind: BlockKind, inlines: Vec<Inline>| Block {
            kind: kind.into(),
            inlines,
            ..Block::default()
        };
        let b = Body {
            text: String::new(),
            rich: Some(RichText {
                blocks: vec![
                    block(
                        BlockKind::Paragraph,
                        vec![
                            run("the doc", "https://docs.example/x", false, false),
                            run("https://in.code", "", true, false),
                            run("secret https://hidden.example", "", false, true),
                            run(" and https://plain.example!", "", false, false),
                        ],
                    ),
                    block(
                        BlockKind::Code,
                        vec![run("https://code.block", "", false, false)],
                    ),
                ],
            }),
        };
        assert_eq!(
            links(&b),
            ["https://docs.example/x", "https://plain.example"]
        );
    }

    #[test]
    fn clipping_keeps_one_line_and_the_limit() {
        assert_eq!(clip("  a \n\t b  ", 10), "a b");
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(clip("ab cd", 5), "ab cd");
        assert_eq!(clip("", 5), "");
        assert_eq!(
            clip("x".repeat(500).as_str(), TITLE_MAX).chars().count(),
            TITLE_MAX
        );
    }
}
