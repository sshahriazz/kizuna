//! Mentions in a body's text (slice 7.4): the tokens the apps write and
//! the server reads, so both see the same mentions.
//!
//! | Token              | Mentions                                         |
//! |--------------------|--------------------------------------------------|
//! | `<@{uuid}>`        | a person (their principal id)                    |
//! | `<@&{uuid}>`       | everyone with a role of the workspace            |
//! | `<!here>`          | the channel's people who are online now          |
//! | `<!channel>`       | everyone who can see the channel                 |
//! | `<!everyone>`      | the same as `<!channel>` (Discord's name for it) |
//!
//! A uuid is written hyphenated (36 characters, either case). Anything
//! else between `<` and `>`, or an unknown name, is plain text. The apps
//! show a token as a chip ("@Mei Chen", "@Design", "@here") and send it
//! back as the token.
//!
//! What the text names is only what was asked: the server keeps a mention
//! only if it may ping (a person who is a member, a role of the workspace
//! that is mentionable, or anything with the channel's `mention_everyone`)
//! and sends what it kept in `Message.mention_*`. Those fields, not the
//! tokens, say whom a message mentions. A formatted body (6.4) carries
//! mention nodes; the server writes them into the text as these tokens
//! (`formatting::checked`), so both read the same mentions.

/// Distinct people and roles one message may mention.
pub const MENTIONS_MAX: usize = 50;
/// The refusal for more than [`MENTIONS_MAX`].
pub const TOO_MANY_MENTIONS: &str = "Mention at most 50 people and roles in one message.";

/// The mentions a text asks for, each once, in the order first written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub users: Vec<[u8; 16]>,
    pub roles: Vec<[u8; 16]>,
    /// `<!here>`.
    pub here: bool,
    /// `<!channel>` or `<!everyone>`.
    pub everyone: bool,
}

impl Asked {
    /// No mentions at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.users.is_empty() && self.roles.is_empty() && !self.here && !self.everyone
    }

    /// Asks for more than a person who is a member may freely ping:
    /// `@here`, `@channel` or `@everyone`.
    #[must_use]
    pub fn broad(&self) -> bool {
        self.here || self.everyone
    }
}

/// The mentions in `text`.
///
/// # Errors
/// [`TOO_MANY_MENTIONS`] for more than [`MENTIONS_MAX`] distinct people
/// and roles.
pub fn mentions(text: &str) -> Result<Asked, &'static str> {
    let mut asked = Asked::default();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else {
            break;
        };
        // A '<' inside means this one wasn't a token: start again there.
        let inner = &rest[..close];
        if inner.contains('<') {
            continue;
        }
        let found = token(inner);
        rest = &rest[close + 1..];
        match found {
            Some(Token::User(id)) if !asked.users.contains(&id) => asked.users.push(id),
            Some(Token::Role(id)) if !asked.roles.contains(&id) => asked.roles.push(id),
            Some(Token::Here) => asked.here = true,
            Some(Token::Everyone) => asked.everyone = true,
            _ => {}
        }
        if asked.users.len() + asked.roles.len() > MENTIONS_MAX {
            return Err(TOO_MANY_MENTIONS);
        }
    }
    Ok(asked)
}

/// The token for a person, as the apps write it.
#[must_use]
pub fn user_token(id: &[u8; 16]) -> String {
    format!("<@{}>", hyphenated(id))
}

/// The token for a role, as the apps write it.
#[must_use]
pub fn role_token(id: &[u8; 16]) -> String {
    format!("<@&{}>", hyphenated(id))
}

enum Token {
    User([u8; 16]),
    Role([u8; 16]),
    Here,
    Everyone,
}

/// What is between `<` and `>`, if it is a token.
fn token(inner: &str) -> Option<Token> {
    match inner {
        "!here" => Some(Token::Here),
        "!channel" | "!everyone" => Some(Token::Everyone),
        _ => {
            let id = inner.strip_prefix('@')?;
            match id.strip_prefix('&') {
                Some(role) => uuid(role).map(Token::Role),
                None => uuid(id).map(Token::User),
            }
        }
    }
}

/// A hyphenated uuid (8-4-4-4-12 hex digits).
fn uuid(s: &str) -> Option<[u8; 16]> {
    let b = s.as_bytes();
    if b.len() != 36 || [8, 13, 18, 23].iter().any(|&i| b[i] != b'-') {
        return None;
    }
    let mut out = [0_u8; 16];
    let mut digits = b.iter().filter(|&&c| c != b'-');
    for byte in &mut out {
        let hi = hex(*digits.next()?)?;
        let lo = hex(*digits.next()?)?;
        *byte = hi << 4 | lo;
    }
    digits.next().is_none().then_some(out)
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn hyphenated(id: &[u8; 16]) -> String {
    let mut s = String::with_capacity(36);
    for (i, byte) in id.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            s.push('-');
        }
        s.push_str(&format!("{byte:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADA: [u8; 16] = [
        0x01, 0x93, 0x4f, 0x2a, 0x7c, 0x10, 0x7d, 0x3e, 0x9a, 0xbc, 0x00, 0x11, 0x22, 0x33, 0x44,
        0x55,
    ];
    const ROLE: [u8; 16] = [7; 16];

    #[test]
    fn tokens_round_trip() {
        assert_eq!(user_token(&ADA), "<@01934f2a-7c10-7d3e-9abc-001122334455>");
        let text = format!("hi {} and {}", user_token(&ADA), role_token(&ROLE));
        assert_eq!(
            mentions(&text),
            Ok(Asked {
                users: vec![ADA],
                roles: vec![ROLE],
                ..Asked::default()
            })
        );
        // Either case.
        assert_eq!(
            mentions("<@01934F2A-7C10-7D3E-9ABC-001122334455>")
                .unwrap()
                .users,
            [ADA]
        );
    }

    #[test]
    fn broad_mentions_are_named() {
        let asked = mentions("<!here> lunch").unwrap();
        assert!(asked.here && !asked.everyone && asked.broad());
        for t in ["<!channel>", "<!everyone>"] {
            let asked = mentions(t).unwrap();
            assert!(asked.everyone && !asked.here, "{t}");
        }
        assert!(!mentions("plain").unwrap().broad());
        assert!(mentions("plain").unwrap().is_empty());
    }

    #[test]
    fn each_is_kept_once_in_the_order_first_written() {
        let (a, b) = (user_token(&ADA), user_token(&[9; 16]));
        let asked = mentions(&format!("{b} {a} {b} {a}")).unwrap();
        assert_eq!(asked.users, [[9; 16], ADA]);
    }

    #[test]
    fn what_isnt_a_token_is_text() {
        for text in [
            "1 < 2 > 0",
            "<@not-a-uuid>",
            "<@01934f2a7c107d3e9abc001122334455>",
            "<@01934f2a-7c10-7d3e-9abc-00112233445>",
            "<@01934f2a-7c10-7d3e-9abc-0011223344zz>",
            "<!someone>",
            "<@&>",
            "<@",
            "<html>",
        ] {
            assert!(mentions(text).unwrap().is_empty(), "{text}");
        }
        // A stray '<' before a token doesn't hide it.
        let text = format!("a < b {}", user_token(&ADA));
        assert_eq!(mentions(&text).unwrap().users, [ADA]);
    }

    #[test]
    fn too_many_mentions_are_refused() {
        let many: String = (0..=MENTIONS_MAX)
            .map(|i| {
                let mut id = [0; 16];
                id[0] = u8::try_from(i).unwrap();
                user_token(&id)
            })
            .collect();
        assert_eq!(mentions(&many), Err(TOO_MANY_MENTIONS));
        let repeated = user_token(&ADA).repeat(MENTIONS_MAX + 5);
        assert_eq!(mentions(&repeated).unwrap().users.len(), 1);
    }
}
