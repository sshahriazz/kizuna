//! What a Kizuna document may contain (the composer's schema, matching the
//! Kizuna markdown AST v1 in the software design §6.5).
//!
//! The document is one Loro rich text, Quill-style:
//! - every block ends with `\n`, and the block's type is stored as marks on
//!   that newline (`list`, `indent`, `quote`, `codeblock`);
//! - inline formatting is marks on character ranges (`bold`, `italic`, …);
//! - a mention is one [`OBJECT`] character carrying a `mention` mark.

use loro::{ExpandType, StyleConfig, StyleConfigMap};

/// The character that stands for an inline object (a mention chip).
pub const OBJECT: char = '\u{FFFC}';

/// Deepest list nesting (three levels: 0, 1, 2).
pub const MAX_INDENT: u8 = 2;

/// Loro mark keys.
pub(crate) mod key {
    pub const BOLD: &str = "bold";
    pub const ITALIC: &str = "italic";
    pub const STRIKE: &str = "strike";
    pub const CODE: &str = "code";
    pub const SPOILER: &str = "spoiler";
    pub const LINK: &str = "link";
    pub const MENTION: &str = "mention";
    pub const LIST: &str = "list";
    pub const INDENT: &str = "indent";
    pub const QUOTE: &str = "quote";
    pub const CODEBLOCK: &str = "codeblock";

    pub const INLINE: [&str; 7] = [BOLD, ITALIC, STRIKE, CODE, SPOILER, LINK, MENTION];
    pub const BLOCK: [&str; 4] = [LIST, INDENT, QUOTE, CODEBLOCK];
}

/// How each mark grows when text is typed at its edges: formatting continues
/// after bold text (as in every editor), links and mentions never grow, and
/// block marks stay on their newline.
pub(crate) fn style_config() -> StyleConfigMap {
    let mut map = StyleConfigMap::new();
    let after = StyleConfig {
        expand: ExpandType::After,
    };
    let none = StyleConfig {
        expand: ExpandType::None,
    };
    for k in [key::BOLD, key::ITALIC, key::STRIKE, key::CODE, key::SPOILER] {
        map.insert(k.into(), after);
    }
    for k in [key::LINK, key::MENTION].into_iter().chain(key::BLOCK) {
        map.insert(k.into(), none);
    }
    map
}

/// A toggleable inline format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    Code,
    Spoiler,
}

impl Mark {
    pub const ALL: [Self; 5] = [
        Self::Bold,
        Self::Italic,
        Self::Strike,
        Self::Code,
        Self::Spoiler,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Bold => key::BOLD,
            Self::Italic => key::ITALIC,
            Self::Strike => key::STRIKE,
            Self::Code => key::CODE,
            Self::Spoiler => key::SPOILER,
        }
    }

    /// The name people see ("Bold").
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Bold => "Bold",
            Self::Italic => "Italic",
            Self::Strike => "Strikethrough",
            Self::Code => "Inline code",
            Self::Spoiler => "Spoiler",
        }
    }
}

/// The inline formatting of a run of text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub spoiler: bool,
    /// Link target (http, https or mailto only; see [`safe_url`]).
    pub link: Option<String>,
}

impl Marks {
    #[must_use]
    pub fn has(&self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Strike => self.strike,
            Mark::Code => self.code,
            Mark::Spoiler => self.spoiler,
        }
    }

    pub fn set(&mut self, mark: Mark, on: bool) {
        match mark {
            Mark::Bold => self.bold = on,
            Mark::Italic => self.italic = on,
            Mark::Strike => self.strike = on,
            Mark::Code => self.code = on,
            Mark::Spoiler => self.spoiler = on,
        }
    }

    #[must_use]
    pub fn with(mut self, mark: Mark) -> Self {
        self.set(mark, true);
        self
    }

    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Bullet or numbered list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListKind {
    Bullet,
    Ordered,
}

/// The type of a block (one line of the document).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Block {
    #[default]
    Paragraph,
    /// A list item, nested `indent` levels deep (0 to [`MAX_INDENT`]).
    List {
        kind: ListKind,
        indent: u8,
    },
    Quote,
    /// One line of a code block; consecutive lines form one block. `lang` may
    /// be empty.
    Code {
        lang: String,
    },
}

impl Block {
    #[must_use]
    pub fn bullet() -> Self {
        Self::List {
            kind: ListKind::Bullet,
            indent: 0,
        }
    }

    #[must_use]
    pub fn ordered() -> Self {
        Self::List {
            kind: ListKind::Ordered,
            indent: 0,
        }
    }

    #[must_use]
    pub fn code() -> Self {
        Self::Code {
            lang: String::new(),
        }
    }

    #[must_use]
    pub fn is_code(&self) -> bool {
        matches!(self, Self::Code { .. })
    }

    /// Same type, ignoring list indent and code language.
    #[must_use]
    pub fn same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::List { kind: a, .. }, Self::List { kind: b, .. }) => a == b,
            (Self::Code { .. }, Self::Code { .. }) => true,
            _ => self == other,
        }
    }
}

/// Who or what a mention points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MentionKind {
    User,
    Channel,
    /// Everyone holding a role.
    Role,
    /// `@here`: whoever is online (no id).
    Here,
    /// `@channel`: everyone in the channel (no id).
    Everyone,
}

impl MentionKind {
    /// Its name where a mention is kept (the document, copied HTML).
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Channel => "channel",
            Self::Role => "role",
            Self::Here => "here",
            Self::Everyone => "everyone",
        }
    }

    /// The kind [`Self::key`] names; `None` for one this app doesn't know.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        [
            Self::User,
            Self::Channel,
            Self::Role,
            Self::Here,
            Self::Everyone,
        ]
        .into_iter()
        .find(|kind| kind.key() == key)
    }

    /// Whether it names someone or something by id (`@here` and `@channel` don't).
    #[must_use]
    pub const fn has_id(self) -> bool {
        !matches!(self, Self::Here | Self::Everyone)
    }
}

/// An inline mention chip ("@Mei Chen", "#design").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mention {
    pub kind: MentionKind,
    pub id: String,
    /// What the chip shows, without the sigil.
    pub label: String,
}

impl Mention {
    #[must_use]
    pub fn user(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            kind: MentionKind::User,
            id: id.into(),
            label: label.into(),
        }
    }

    #[must_use]
    pub fn channel(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            kind: MentionKind::Channel,
            id: id.into(),
            label: label.into(),
        }
    }

    /// Everyone holding role `id`.
    #[must_use]
    pub fn role(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            kind: MentionKind::Role,
            id: id.into(),
            label: label.into(),
        }
    }

    /// `@here`.
    #[must_use]
    pub fn here() -> Self {
        Self {
            kind: MentionKind::Here,
            id: String::new(),
            label: "here".into(),
        }
    }

    /// `@channel`.
    #[must_use]
    pub fn everyone() -> Self {
        Self {
            kind: MentionKind::Everyone,
            id: String::new(),
            label: "channel".into(),
        }
    }

    /// "@Mei Chen" or "#design".
    #[must_use]
    pub fn display(&self) -> String {
        let sigil = match self.kind {
            MentionKind::Channel => '#',
            _ => '@',
        };
        format!("{sigil}{}", self.label)
    }

    /// The stored mark value: `user\u{1f}id\u{1f}label`.
    pub(crate) fn encode(&self) -> String {
        let kind = self.kind.key();
        format!("{kind}\u{1f}{}\u{1f}{}", self.id, self.label)
    }

    pub(crate) fn decode(value: &str) -> Option<Self> {
        let mut parts = value.splitn(3, '\u{1f}');
        let kind = MentionKind::of_key(parts.next()?)?;
        Some(Self {
            kind,
            id: parts.next()?.to_owned(),
            label: parts.next()?.to_owned(),
        })
    }
}

/// `Some(url)` if it is safe to keep as a link: http(s) and mailto only, so a
/// pasted `javascript:` link becomes plain text.
#[must_use]
pub fn safe_url(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len());
    ok.then(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_round_trip_through_their_mark_value() {
        let m = Mention::user("u1", "Mei Chen");
        assert_eq!(Mention::decode(&m.encode()), Some(m.clone()));
        assert_eq!(m.display(), "@Mei Chen");
        assert_eq!(Mention::decode("nonsense"), None);
        for (m, shown) in [
            (Mention::channel("c1", "design"), "#design"),
            (Mention::role("r1", "Design team"), "@Design team"),
            (Mention::here(), "@here"),
            (Mention::everyone(), "@channel"),
        ] {
            assert_eq!(Mention::decode(&m.encode()), Some(m.clone()));
            assert_eq!(m.display(), shown);
        }
    }

    #[test]
    fn only_web_and_mail_links_survive() {
        assert_eq!(
            safe_url(" https://kizuna.app/x "),
            Some("https://kizuna.app/x".into())
        );
        assert_eq!(safe_url("mailto:a@b.c"), Some("mailto:a@b.c".into()));
        assert_eq!(safe_url("javascript:alert(1)"), None);
        assert_eq!(safe_url("JaVaScRiPt:alert(1)"), None);
        assert_eq!(safe_url("data:text/html,x"), None);
        assert_eq!(safe_url("https://"), None);
    }
}
