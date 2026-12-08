//! Formatting and system events in a person's data export (slice 14.1
//! follow-up; docs/03 §12.3): a message's formatted body as plain JSON
//! next to its text (`rich`: Kizuna markdown AST v1, formatting.proto,
//! field for field), and what a system message says (`event`).

use kizuna_contract_messaging::{
    self as contract, Block, BlockKind, Inline, MentionKind, RichText, inline::Node,
    system_event::Event,
};
use serde_json::{Map, Value, json};
use uuid::Uuid;

fn id_of(bytes: &[u8]) -> Option<String> {
    Uuid::from_slice(bytes).ok().map(|u| u.to_string())
}

fn block_kind(kind: i32) -> &'static str {
    match BlockKind::try_from(kind) {
        Ok(BlockKind::Bullet) => "bullet",
        Ok(BlockKind::Ordered) => "ordered",
        Ok(BlockKind::Quote) => "quote",
        Ok(BlockKind::Code) => "code",
        _ => "paragraph",
    }
}

fn mention_kind(kind: i32) -> &'static str {
    match MentionKind::try_from(kind) {
        Ok(MentionKind::User) => "user",
        Ok(MentionKind::Role) => "role",
        Ok(MentionKind::Channel) => "channel",
        Ok(MentionKind::Here) => "here",
        Ok(MentionKind::Everyone) => "everyone",
        _ => "unknown",
    }
}

fn inline(i: &Inline) -> Option<Value> {
    Some(match i.node.as_ref()? {
        Node::Run(r) => {
            let mut o = Map::new();
            o.insert("text".into(), json!(r.text));
            for (mark, on) in [
                ("bold", r.bold),
                ("italic", r.italic),
                ("strike", r.strike),
                ("code", r.code),
                ("spoiler", r.spoiler),
            ] {
                if on {
                    o.insert(mark.into(), json!(true));
                }
            }
            if !r.link.is_empty() {
                o.insert("link".into(), json!(r.link));
            }
            Value::Object(o)
        }
        Node::Mention(m) => {
            let mut o = Map::new();
            o.insert("mention".into(), json!(mention_kind(m.kind)));
            if let Some(id) = id_of(&m.id) {
                o.insert("id".into(), json!(id));
            }
            Value::Object(o)
        }
    })
}

fn block(b: &Block) -> Value {
    let mut o = Map::new();
    o.insert("kind".into(), json!(block_kind(b.kind)));
    if b.indent > 0 {
        o.insert("indent".into(), json!(b.indent));
    }
    if !b.lang.is_empty() {
        o.insert("lang".into(), json!(b.lang));
    }
    let inlines: Vec<Value> = b.inlines.iter().filter_map(inline).collect();
    o.insert("inlines".into(), Value::Array(inlines));
    Value::Object(o)
}

/// A formatted body as JSON: `{"blocks": [...]}`.
#[must_use]
pub(super) fn rich(r: &RichText) -> Value {
    json!({ "blocks": r.blocks.iter().map(block).collect::<Vec<_>>() })
}

/// What a system message says: `{"what": "joined"}` or `{"what":
/// "pinned", "message_id": ...}`; `{"what": "unknown"}` for an event this
/// server doesn't know.
#[must_use]
pub(super) fn event(e: &contract::SystemEvent) -> Value {
    match &e.event {
        Some(Event::Joined(_)) => json!({ "what": "joined" }),
        Some(Event::Pinned(p)) => json!({ "what": "pinned", "message_id": id_of(&p.message_id) }),
        None => json!({ "what": "unknown" }),
    }
}

#[cfg(test)]
mod tests {
    use kizuna_contract_messaging::{MentionNode, Run, SystemPinned};

    use super::*;

    #[test]
    fn a_formatted_body_keeps_every_node() {
        let id = Uuid::now_v7();
        let r = RichText {
            blocks: vec![
                Block {
                    kind: BlockKind::Bullet.into(),
                    indent: 1,
                    inlines: vec![
                        Inline {
                            node: Some(Node::Run(Run {
                                text: "see".into(),
                                bold: true,
                                link: "https://example.com".into(),
                                ..Run::default()
                            })),
                        },
                        Inline {
                            node: Some(Node::Mention(MentionNode {
                                kind: MentionKind::User.into(),
                                id: id.as_bytes().to_vec(),
                            })),
                        },
                    ],
                    ..Block::default()
                },
                Block {
                    kind: BlockKind::Code.into(),
                    lang: "rust".into(),
                    inlines: vec![Inline {
                        node: Some(Node::Run(Run {
                            text: "fn main() {}".into(),
                            ..Run::default()
                        })),
                    }],
                    ..Block::default()
                },
            ],
        };
        assert_eq!(
            rich(&r),
            json!({ "blocks": [
                { "kind": "bullet", "indent": 1, "inlines": [
                    { "text": "see", "bold": true, "link": "https://example.com" },
                    { "mention": "user", "id": id.to_string() },
                ]},
                { "kind": "code", "lang": "rust", "inlines": [{ "text": "fn main() {}" }] },
            ]})
        );
    }

    #[test]
    fn a_system_message_says_what_happened() {
        let pinned = Uuid::now_v7();
        let e = |event| contract::SystemEvent { event };
        assert_eq!(
            event(&e(Some(Event::Joined(contract::Joined {})))),
            json!({ "what": "joined" })
        );
        assert_eq!(
            event(&e(Some(Event::Pinned(SystemPinned {
                message_id: pinned.as_bytes().to_vec(),
            })))),
            json!({ "what": "pinned", "message_id": pinned.to_string() })
        );
        assert_eq!(event(&e(None)), json!({ "what": "unknown" }));
    }
}
