//! One kept send as bytes: its key in [`Table::Outbox`] and its value, in
//! the engine's layout version [`FORMAT`] (the store never looks inside).
//!
//! - **The key:** the signed-in person's id (16 bytes), then the send's
//!   number in the order written (8 bytes, big-endian): a person's sends
//!   sort together, in order, and another person's never match.
//! - **The value:** JSON (`serde_json`, already the engine's): what the
//!   send carries (channel, words, its formatted lines (F-C31,
//!   `formatted`), reply, thread copy, forum post, files), when it was
//!   written, the idempotency key it went with, how many runs sent
//!   it, and why it failed if it did. Ids are their UUID text. Read back,
//!   everything is checked as a new send is (the body rule, which lets a
//!   send with files have no words, or the formatting rules; the options'
//!   rules); anything else is damaged, never shown or sent.
//!
//! [`Table::Outbox`]: crate::local_store::Table::Outbox

use kizuna_client_core::backend::{
    ApiError, AttachmentId, BackendError, ChannelId, ForumTagId, IdempotencyKey, MessageId,
    NewPost, Refusal, SendOptions, ServerCode, words_to_send,
};
use serde::{Deserialize, Serialize};

use super::formatted::{self, Line};

/// The engine's layout of what the local store keeps
/// ([`crate::local_store::LocalStore::format`]): 1 is this one, the
/// outbox's rows (O4) and the snapshots' (O5, `crate::snapshots`); no
/// app opened a store before both were in it.
pub(crate) const FORMAT: u32 = 1;

/// The most a kept value may be: the most words the whole outbox holds
/// ([`super::OUTBOX_BYTES_MAX`], a formatted body's links counted),
/// escaped at most 6-fold as JSON, and the rest (a formatted body's at
/// most 2,000 spans, the formatting rules' `INLINES_MAX`, a few dozen
/// bytes each), far below it. Past it, it is damaged.
const VALUE_MAX: usize = 16 * 1024 * 1024;

/// A person's id: the first 16 bytes of each key.
pub(crate) type Owner = [u8; 16];

/// The key of `owner`'s send number `seq`.
pub(crate) fn key(owner: &Owner, seq: u64) -> Vec<u8> {
    let mut key = Vec::with_capacity(24);
    key.extend_from_slice(owner);
    key.extend_from_slice(&seq.to_be_bytes());
    key
}

/// The send number in `key`, if it is one of `owner`'s.
pub(crate) fn seq_of(key: &[u8], owner: &Owner) -> Option<u64> {
    let seq = key.strip_prefix(owner.as_slice())?;
    Some(u64::from_be_bytes(seq.try_into().ok()?))
}

/// A send as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptSend {
    pub(crate) channel: ChannelId,
    /// Checked with [`words_to_send`] (empty only with files; the
    /// server's text for a formatted body, `options.formatted`).
    pub(crate) text: String,
    pub(crate) options: SendOptions,
    /// When it was written (ms since the epoch).
    pub(crate) written_at_ms: i64,
    /// The key it went with (`None`: it never went, or the backend names
    /// no keys).
    pub(crate) key: Option<IdempotencyKey>,
    /// How many runs of the app sent it (0: it never went).
    pub(crate) attempts: u32,
    /// Why it failed (`None`: on its way). Only the server's code, words
    /// and error id are kept; a refusal made here comes back as
    /// [`Refusal::NotConnected`].
    pub(crate) failed: Option<BackendError>,
}

#[derive(Serialize, Deserialize)]
struct Value {
    channel: String,
    text: String,
    /// Its formatted lines (F-C31), if it is formatted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    formatted: Option<Vec<Line>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    also_to_channel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new_post: Option<Post>,
    /// The files it carries (F-C24), as their UUID text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<String>,
    written_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<[u8; 16]>,
    attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed: Option<Why>,
}

#[derive(Serialize, Deserialize)]
struct Post {
    title: String,
    tags: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Why {
    Server {
        code: i32,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error_id: Option<String>,
    },
    NotUnderstood,
    NotSent,
}

/// `send` as bytes.
///
/// # Errors
/// It can't be written as JSON (it always can: plain strings and numbers).
pub(crate) fn encode(send: &KeptSend) -> Result<Vec<u8>, String> {
    let value = Value {
        channel: send.channel.to_string(),
        text: send.text.clone(),
        formatted: send.options.formatted.as_ref().map(formatted::encode),
        reply_to: send.options.reply_to.map(|m| m.to_string()),
        also_to_channel: send.options.also_to_channel,
        new_post: send.options.new_post.as_ref().map(|p| Post {
            title: p.title.clone(),
            tags: p.tags.iter().map(ToString::to_string).collect(),
        }),
        files: send.options.files.iter().map(ToString::to_string).collect(),
        written_at_ms: send.written_at_ms,
        key: send.key.map(|k| k.0),
        attempts: send.attempts,
        failed: send.failed.as_ref().map(|why| match why {
            BackendError::Api(e) => Why::Server {
                code: e.code.raw(),
                message: e.message.clone(),
                error_id: e.error_id.clone(),
            },
            BackendError::NotUnderstood => Why::NotUnderstood,
            BackendError::Refused(_) => Why::NotSent,
        }),
    };
    serde_json::to_vec(&value).map_err(|e| format!("not written ({})", json_error(&e)))
}

/// The send in `bytes`, checked as a new one is.
///
/// # Errors
/// What is wrong with it, in words for the log (never its contents).
pub(crate) fn decode(bytes: &[u8]) -> Result<KeptSend, String> {
    if bytes.len() > VALUE_MAX {
        return Err(format!("{} bytes, past the most a send takes", bytes.len()));
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("not JSON ({})", json_error(&e)))?;
    let channel = ChannelId::parse(&value.channel).map_err(|_| "its channel's id")?;
    let files = value
        .files
        .iter()
        .map(|f| AttachmentId::parse(f))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "a file's id")?;
    let rich = value.formatted.map(formatted::decode).transpose()?;
    let (text, formatted) = words_to_send(&value.text, rich, !files.is_empty())
        .map_err(|_| "its words break the body rule")?;
    let reply_to = match value.reply_to {
        Some(id) => Some(MessageId::parse(&id).map_err(|_| "its reply's id")?),
        None => None,
    };
    let new_post = match value.new_post {
        Some(post) => Some(NewPost {
            title: post.title,
            tags: post
                .tags
                .iter()
                .map(|t| ForumTagId::parse(t))
                .collect::<Result<_, _>>()
                .map_err(|_| "a tag's id")?,
        }),
        None => None,
    };
    let options = SendOptions {
        reply_to,
        also_to_channel: value.also_to_channel,
        new_post,
        files,
        formatted,
    };
    options
        .check()
        .map_err(|_| "what it carries breaks the send's rules")?;
    let failed = value.failed.map(|why| match why {
        Why::Server {
            code,
            message,
            error_id,
        } => BackendError::Api(ApiError {
            code: ServerCode::from_wire(code),
            message,
            retry_after: None,
            error_id,
        }),
        Why::NotUnderstood => BackendError::NotUnderstood,
        Why::NotSent => BackendError::Refused(Refusal::NotConnected),
    });
    Ok(KeptSend {
        channel,
        text,
        options,
        written_at_ms: value.written_at_ms,
        key: value.key.map(IdempotencyKey),
        attempts: value.attempts,
        failed,
    })
}

/// What is wrong with some JSON, for the log: its kind and where, never
/// the words around it (serde's own message can quote the value, and
/// values hold people's messages).
pub(crate) fn json_error(e: &serde_json::Error) -> String {
    format!(
        "{:?} at line {}, column {}",
        e.classify(),
        e.line(),
        e.column()
    )
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::body::{Marks, Mention, Span};
    use kizuna_client_core::backend::{ErrorCode, Formatted, FormattedLine, Id, LineKind};

    use super::*;

    fn send() -> KeptSend {
        KeptSend {
            channel: Id::from_bytes([1; 16]),
            text: "a reply in a forum <@01020304-0506-0708-090a-0b0c0d0e0f10>".into(),
            options: SendOptions {
                reply_to: Some(Id::from_bytes([2; 16])),
                also_to_channel: true,
                new_post: Some(NewPost {
                    title: "A post".into(),
                    tags: vec![Id::from_bytes([3; 16])],
                }),
                files: vec![Id::from_bytes([4; 16]), Id::from_bytes([5; 16])],
                formatted: None,
            },
            written_at_ms: 1_800_000_000_000,
            key: Some(IdempotencyKey([9; 16])),
            attempts: 2,
            failed: Some(BackendError::Api(
                ApiError::new(ErrorCode::Forbidden, "No.").with_error_id("e1"),
            )),
        }
    }

    #[test]
    fn a_send_reads_back_as_written() {
        let send = send();
        assert_eq!(decode(&encode(&send).unwrap()), Ok(send.clone()));
        let plain = KeptSend {
            options: SendOptions::default(),
            key: None,
            attempts: 0,
            failed: Some(BackendError::Refused(Refusal::NotResent)),
            ..send
        };
        let back = decode(&encode(&plain).unwrap()).unwrap();
        assert_eq!(
            back.failed,
            Some(BackendError::Refused(Refusal::NotConnected)),
            "a refusal made here comes back as not sent"
        );
        assert_eq!((back.options, back.key), (SendOptions::default(), None));
    }

    #[test]
    fn a_send_with_files_may_have_no_words_and_keeps_them() {
        let only_files = KeptSend {
            text: String::new(),
            ..send()
        };
        let back = decode(&encode(&only_files).unwrap()).unwrap();
        assert_eq!(back, only_files);
        assert_eq!(back.options.files.len(), 2, "its files come back");
        let words_only = KeptSend {
            text: String::new(),
            options: SendOptions::default(),
            ..send()
        };
        assert!(
            decode(&encode(&words_only).unwrap()).is_err(),
            "no words and no files breaks the body rule"
        );
        let mut twice = send();
        twice.options.files = vec![Id::from_bytes([4; 16]); 2];
        assert!(decode(&encode(&twice).unwrap()).is_err(), "a file twice");
    }

    fn text(text: &str, marks: Marks) -> Span {
        Span::Text {
            text: text.into(),
            marks,
        }
    }

    /// A bold link in a bullet, a mention in a quote, a line of code.
    fn formatted() -> Formatted {
        let link = Marks {
            bold: true,
            link: Some("https://kizuna.chat".into()),
            ..Marks::default()
        };
        Formatted {
            lines: vec![
                FormattedLine {
                    kind: LineKind::Bullet { indent: 1 },
                    spans: vec![text("see ", Marks::default()), text("this", link)],
                },
                FormattedLine {
                    kind: LineKind::Quote,
                    spans: vec![
                        text("ask ", Marks::default()),
                        Span::Mention(Mention::Person(Id::from_bytes([7; 16]))),
                    ],
                },
                FormattedLine {
                    kind: LineKind::Code {
                        lang: "rust".into(),
                    },
                    spans: vec![text("let x = 1;", Marks::default())],
                },
            ],
        }
    }

    #[test]
    fn a_formatted_send_reads_back_formatted() {
        let mut send = send();
        send.options.formatted = Some(formatted());
        send.text = formatted().text();
        assert_eq!(decode(&encode(&send).unwrap()), Ok(send.clone()));

        // A plain one comes back as plain words, as a new send goes.
        let mut plain = send.clone();
        plain.options.formatted = Some(Formatted {
            lines: vec![FormattedLine::paragraph(vec![text(
                " hi ",
                Marks::default(),
            )])],
        });
        let back = decode(&encode(&plain).unwrap()).unwrap();
        assert_eq!((back.text.as_str(), back.options.formatted), ("hi", None));

        // Broken by the formatting rules: damaged.
        let mut bad = send.clone();
        if let Some(f) = &mut bad.options.formatted {
            f.lines[0].spans[1] = text(
                "this",
                Marks {
                    link: Some("javascript:alert(1)".into()),
                    ..Marks::default()
                },
            );
        }
        assert!(decode(&encode(&bad).unwrap()).is_err(), "a bad link");
        let mut deep = send;
        if let Some(f) = &mut deep.options.formatted {
            f.lines[0].kind = LineKind::Bullet { indent: 3 };
        }
        assert!(decode(&encode(&deep).unwrap()).is_err(), "too deep");
        assert!(
            decode(br#"{"channel":"01010101-0101-0101-0101-010101010101","text":"a","formatted":[{"kind":"quote","indent":1,"spans":[]}],"written_at_ms":0,"attempts":0}"#)
                .is_err(),
            "an indented quote"
        );
    }

    #[test]
    fn keys_are_the_owner_s_in_order() {
        let (ada, bob) = ([1; 16], [2; 16]);
        assert!(key(&ada, 1) < key(&ada, 256));
        assert_eq!(seq_of(&key(&ada, 7), &ada), Some(7));
        assert_eq!(seq_of(&key(&ada, 7), &bob), None);
        assert_eq!(seq_of(&ada, &ada), None, "no number");
    }

    #[test]
    fn anything_else_is_damaged() {
        let mut bad = send();
        bad.text = " ".into();
        bad.options.files.clear();
        assert!(decode(&encode(&bad).unwrap()).is_err(), "the body rule");
        let mut bad = send();
        if let Some(post) = &mut bad.options.new_post {
            post.title = String::new();
        }
        assert!(decode(&encode(&bad).unwrap()).is_err(), "the post's rules");
        assert!(decode(b"{\"channel\":\"x\"}").is_err());
        assert!(decode(&vec![b' '; VALUE_MAX + 1]).is_err());
    }

    /// Serde quotes a mistyped value; the log never gets it.
    #[test]
    fn a_damaged_send_s_error_holds_none_of_its_words() {
        let Err(why) = decode(br#"{"written_at_ms":"meet me at the secret place"}"#) else {
            panic!("damaged");
        };
        assert!(!why.contains("secret"), "{why}");
        assert!(why.contains("line 1"), "{why}");
    }
}
