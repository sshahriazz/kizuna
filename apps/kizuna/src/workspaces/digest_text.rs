//! What a digest says (slice 13.4): plain text, built when it is sent.
//! Who and where, and a short snippet of what was written (the owner's
//! decision, 2026-12-08; [`super::digest_snippet`]): that text leaves
//! kizuna's encryption in the mail.

use kizuna_module_readstate::Digest;

/// Lines listed per section; the rest are counted.
pub const LINES_MAX: usize = 15;

/// A mention or reply, named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionLine {
    pub actor: String,
    /// `#general (Studio)`, or `a direct message`.
    pub place: String,
    pub reply: bool,
    /// The message's snippet; `None`: unreadable, gone or empty.
    pub snippet: Option<String>,
}

/// A direct message with unread messages, named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmLine {
    /// The others in it, or the group's name.
    pub with: String,
    pub unread: i64,
    /// Its newest message's snippet.
    pub snippet: Option<String>,
}

/// What is new for one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gathered {
    pub name: String,
    pub every: Digest,
    pub mentions: Vec<MentionLine>,
    pub dms: Vec<DmLine>,
}

impl Gathered {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mentions.is_empty() && self.dms.is_empty()
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The subject and text of `g`'s digest, ending with `unsubscribe`.
#[must_use]
pub fn compose(g: &Gathered, unsubscribe: &str) -> (String, String) {
    let mut parts = Vec::new();
    if !g.mentions.is_empty() {
        parts.push(plural(g.mentions.len(), "mention", "mentions"));
    }
    if !g.dms.is_empty() {
        parts.push(plural(g.dms.len(), "direct message", "direct messages"));
    }
    let subject = format!("Kizuna: {} unread", parts.join(" and "));
    let mut text = format!("Hi {},\n\nWhile you were away on Kizuna:\n", g.name);
    if !g.mentions.is_empty() {
        text.push_str(&format!("\nMentions and replies ({})\n", g.mentions.len()));
        for m in g.mentions.iter().take(LINES_MAX) {
            let what = if m.reply {
                "replied to you"
            } else {
                "mentioned you"
            };
            text.push_str(&format!("- {} {what} in {}\n", m.actor, m.place));
            if let Some(s) = &m.snippet {
                text.push_str(&format!("  \"{s}\"\n"));
            }
        }
        if g.mentions.len() > LINES_MAX {
            text.push_str(&format!("- and {} more\n", g.mentions.len() - LINES_MAX));
        }
    }
    if !g.dms.is_empty() {
        text.push_str(&format!("\nDirect messages ({})\n", g.dms.len()));
        for d in g.dms.iter().take(LINES_MAX) {
            let unread = plural(
                usize::try_from(d.unread).unwrap_or(0),
                "unread message",
                "unread messages",
            );
            text.push_str(&format!("- {}: {unread}\n", d.with));
            if let Some(s) = &d.snippet {
                text.push_str(&format!("  Latest: \"{s}\"\n"));
            }
        }
        if g.dms.len() > LINES_MAX {
            text.push_str(&format!("- and {} more\n", g.dms.len() - LINES_MAX));
        }
    }
    let every = if g.every == Digest::Weekly {
        "weekly"
    } else {
        "daily"
    };
    text.push_str(&format!(
        "\nOpen Kizuna to read them.\n\n--\nYou get this {every} digest because you turned it on in \
         Settings > Notifications.\nUnsubscribe: {unsubscribe}\n"
    ));
    (subject, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digest_names_who_and_where_and_counts_the_rest() {
        let mut g = Gathered {
            name: "Ada".into(),
            every: Digest::Daily,
            mentions: vec![
                MentionLine {
                    actor: "Bo".into(),
                    place: "#general (Studio)".into(),
                    reply: false,
                    snippet: Some("Ship it on Friday?".into()),
                },
                MentionLine {
                    actor: "Cy".into(),
                    place: "#design (Studio)".into(),
                    reply: true,
                    snippet: None,
                },
            ],
            dms: vec![DmLine {
                with: "Bo".into(),
                unread: 1,
                snippet: Some("Lunch?".into()),
            }],
        };
        let (subject, text) = compose(&g, "https://k.example.org/u?t=ab");
        assert_eq!(subject, "Kizuna: 2 mentions and 1 direct message unread");
        for want in [
            "Hi Ada,",
            "- Bo mentioned you in #general (Studio)\n  \"Ship it on Friday?\"\n- Cy",
            "- Cy replied to you in #design (Studio)\n\nDirect",
            "Direct messages (1)\n- Bo: 1 unread message\n  Latest: \"Lunch?\"",
            "this daily digest",
            "Unsubscribe: https://k.example.org/u?t=ab",
        ] {
            assert!(text.contains(want), "{want} missing:\n{text}");
        }
        g.mentions = (0..20)
            .map(|i| MentionLine {
                actor: format!("P{i}"),
                place: "#x (S)".into(),
                reply: false,
                snippet: None,
            })
            .collect();
        g.dms.clear();
        g.every = Digest::Weekly;
        let (subject, text) = compose(&g, "u");
        assert_eq!(subject, "Kizuna: 20 mentions unread");
        assert!(text.contains("- and 5 more") && !text.contains("P15 ") && text.contains("weekly"));
        assert!(!text.contains("Direct messages"));
        g.mentions.clear();
        assert!(g.is_empty());
    }
}
