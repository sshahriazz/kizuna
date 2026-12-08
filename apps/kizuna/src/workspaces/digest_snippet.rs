//! A message's snippet in the email digest (follow-up of slice 13.4; the
//! owner's decision, 2026-12-08): about [`SNIPPET_MAX`] characters of its
//! text, cut on a word boundary, made safe for a plain-text mail.
//!
//! - **Mentions** read as people do: `<@id>` as "@" and their name,
//!   `<!here>` / `<!channel>` / `<!everyone>` as written, a role as
//!   "@role".
//! - **No tricks:** control characters and line breaks become spaces (a
//!   snippet is one line, so it can't pose as the mail's own lines);
//!   direction overrides and invisible characters go; anything a mail
//!   client would turn into a link (a URL, `www.`, a domain, an address)
//!   becomes `[link]`, so the digest never carries a clickable link from
//!   someone else under kizuna's name.
//!
//! The text leaves kizuna's encryption in the mail.

use uuid::Uuid;

/// About how many characters a snippet keeps.
pub const SNIPPET_MAX: usize = 100;
/// A cut on a word boundary keeps at least this many.
const SNIPPET_MIN: usize = 60;

/// What stands for a link.
pub const LINK: &str = "[link]";

/// `text`'s snippet, its mentions named by `name_of`; `None` when nothing
/// is left to show.
#[must_use]
pub fn snippet(text: &str, name_of: &dyn Fn(Uuid) -> Option<String>) -> Option<String> {
    let named = named(text, name_of);
    let words: Vec<String> = named
        .chars()
        .filter(|c| !invisible(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .map(|w| {
            if looks_like_link(w) {
                LINK.to_owned()
            } else {
                w.to_owned()
            }
        })
        .collect();
    let flat = words.join(" ");
    if flat.is_empty() {
        return None;
    }
    Some(cut(&flat))
}

/// Cut to about [`SNIPPET_MAX`] characters on a word boundary, with "…".
fn cut(s: &str) -> String {
    if s.chars().count() <= SNIPPET_MAX {
        return s.to_owned();
    }
    let head: String = s.chars().take(SNIPPET_MAX).collect();
    let at = head
        .char_indices()
        .rev()
        .find(|(i, c)| *c == ' ' && head[..*i].chars().count() >= SNIPPET_MIN)
        .map(|(i, _)| i);
    let kept = at.map_or(head.as_str(), |i| &head[..i]);
    format!("{}…", kept.trim_end())
}

/// Direction overrides, zero-width and other invisible characters.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

/// Whether a mail client would likely make `word` a link.
fn looks_like_link(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    let lower = w.to_lowercase();
    if lower.contains("://")
        || lower.starts_with("www.")
        || lower.starts_with("mailto:")
        || (lower.contains('@') && lower.contains('.'))
    {
        return true;
    }
    let host = w.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    match host.rsplit_once('.') {
        Some((name, tld)) => {
            !name.is_empty()
                && name.chars().any(char::is_alphanumeric)
                && tld.chars().count() >= 2
                && tld.chars().all(char::is_alphabetic)
        }
        None => false,
    }
}

/// `text` with its mention tokens as people read them.
fn named(text: &str, name_of: &dyn Fn(Uuid) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let inner = &after[..close];
        let shown = match inner {
            "!here" => Some("@here".to_owned()),
            "!channel" => Some("@channel".to_owned()),
            "!everyone" => Some("@everyone".to_owned()),
            _ => match inner.strip_prefix("@&") {
                Some(id) => Uuid::parse_str(id).ok().map(|_| "@role".to_owned()),
                None => inner
                    .strip_prefix('@')
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .map(|id| format!("@{}", name_of(id).unwrap_or_else(|| "someone".into()))),
            },
        };
        match shown {
            Some(s) => {
                out.push_str(&s);
                rest = &after[close + 1..];
            }
            None => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: Uuid) -> Option<String> {
        None
    }

    #[test]
    fn a_short_message_is_kept_whole_on_one_line() {
        assert_eq!(
            snippet("Ship it\non Friday?\t ok", &none).as_deref(),
            Some("Ship it on Friday? ok")
        );
        assert_eq!(snippet(" \n\t", &none), None);
        assert_eq!(snippet("", &none), None);
    }

    #[test]
    fn a_long_message_is_cut_on_a_word_boundary() {
        let long = "word ".repeat(40);
        let s = snippet(&long, &none).unwrap();
        assert!(s.ends_with("word…"), "{s}");
        assert!(s.chars().count() <= SNIPPET_MAX + 1);
        assert!(s.chars().count() >= SNIPPET_MIN);
        // One long word: cut where it must.
        let one = "a".repeat(300);
        let s = snippet(&one, &none).unwrap();
        assert_eq!(s.chars().count(), SNIPPET_MAX + 1);
        // Characters, not bytes.
        let kana = "あいうえお ".repeat(30);
        let s = snippet(&kana, &none).unwrap();
        assert!(s.chars().count() <= SNIPPET_MAX + 1 && s.ends_with('…'));
    }

    #[test]
    fn mentions_read_as_names() {
        let ada = Uuid::now_v7();
        let role = Uuid::now_v7();
        let name_of = |p: Uuid| (p == ada).then(|| "Ada".to_owned());
        let text = format!(
            "<@{ada}> and <@{}> <@&{role}> <!here> <!channel> <!everyone> <b> 1<2",
            Uuid::now_v7()
        );
        assert_eq!(
            snippet(&text, &name_of).as_deref(),
            Some("@Ada and @someone @role @here @channel @everyone <b> 1<2")
        );
    }

    #[test]
    fn links_and_tricks_are_defused() {
        for (text, want) in [
            (
                "Reset at https://evil.example/login now",
                "Reset at [link] now",
            ),
            ("see www.example.org.", "see [link]"),
            ("mail me@example.org", "mail [link]"),
            ("go to example.com/reset", "go to [link]"),
            ("(evil.co)", "[link]"),
            ("mailto:x@y.z", "[link]"),
            ("e.g. 3.14 is pi, v1.2", "e.g. 3.14 is pi, v1.2"),
            ("ok\u{202E}gnp.exe", "[link]"),
            ("zero\u{200B}width", "zerowidth"),
            ("line\r\nUnsubscribe: x", "line Unsubscribe: x"),
        ] {
            assert_eq!(snippet(text, &none).as_deref(), Some(want), "{text:?}");
        }
    }
}
