//! Invite links handed to the app from outside (owner decision D10, G78): a `kizuna://` link
//! (`kizuna-dev://` for Kizuna Dev) or the server's https link, opened from a browser or mail. The system hands the app the
//! link (`kizuna_client_core::backend::links::opened` reads it); this says what the join
//! screen does with it: look the code up, or say the invite is for another server.
//!
//! The app talks to one server. An invite made on another one can't be looked up here, so
//! the join screen says whose it is and how to use it, instead of a misleading "no such
//! invite". This build connects to its one server only (the server picker says the same), so
//! the words don't send anyone to sign out or pick another server, signed in or not.
//!
//! **Not in docs/04 yet** (the copy pass): [`elsewhere`]'s words.

use kizuna_client_core::backend::invites::display_code;
use kizuna_client_core::backend::links::{OpenedInvite, host_of, opened};

/// What an opened link asks of the join screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOpened {
    /// An invite on this server: the code (as people read it) goes in the field and is
    /// looked up.
    Invite { shown_code: String },
    /// An invite made on another server: said under the field.
    Elsewhere { theirs: String, ours: String },
}

/// What `url`, handed to the app, asks of it, the app's server being at `base` (none: the
/// sample, which takes any) and its own link scheme `scheme`
/// (`kizuna_client_core::backend::links::app_scheme`). `None`: not an invite link for this
/// app (nothing happens but the app coming forward).
#[must_use]
pub fn route(url: &str, base: Option<&str>, scheme: &str) -> Option<LinkOpened> {
    let OpenedInvite { host, code } = opened(url, scheme)?;
    let ours = base.and_then(host_of);
    Some(match ours {
        Some(ours) if ours != host => LinkOpened::Elsewhere { theirs: host, ours },
        _ => LinkOpened::Invite {
            shown_code: display_code(&code),
        },
    })
}

/// "This invite is for chat.other.org. This version of Kizuna connects to chat.example.org
/// only, for now, …" (the same whether someone is signed in or not).
#[must_use]
pub fn elsewhere(theirs: &str, ours: &str) -> String {
    format!(
        "This invite is for {theirs}. This version of Kizuna connects to {ours} only, for \
         now, so it can't open it here. Ask for an invite on {ours}, or open the link in a \
         browser to see where to go."
    )
}

/// An invite link that came while a join was on its way, which then succeeded: said after
/// "Joined …", so it isn't lost. "Another invite link came in: 8XK2-PQ7M-4D9R. …"
#[must_use]
pub fn waited(link: &LinkOpened) -> String {
    match link {
        LinkOpened::Invite { shown_code } => format!(
            "Another invite link came in: {shown_code}. Open it again, or use Join with an \
             invite, to see it."
        ),
        LinkOpened::Elsewhere { theirs, ours } => elsewhere(theirs, ours),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEME: &str = "kizuna";

    #[test]
    fn a_link_to_this_server_is_looked_up() {
        let base = Some("https://chat.example.org/");
        for url in [
            "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R",
            "https://chat.example.org/invite/8xk2pq7m4d9r",
        ] {
            assert_eq!(
                route(url, base, SCHEME),
                Some(LinkOpened::Invite {
                    shown_code: "8XK2-PQ7M-4D9R".into()
                }),
                "{url}"
            );
        }
        // The sample takes any server's.
        assert!(matches!(
            route("kizuna://elsewhere.org/invite/8XK2-PQ7M-4D9R", None, SCHEME),
            Some(LinkOpened::Invite { .. })
        ));
    }

    #[test]
    fn another_servers_invite_says_whose_it_is() {
        let opened = route(
            "kizuna://chat.other.org/invite/8XK2-PQ7M-4D9R",
            Some("https://chat.example.org"),
            SCHEME,
        );
        assert_eq!(
            opened,
            Some(LinkOpened::Elsewhere {
                theirs: "chat.other.org".into(),
                ours: "chat.example.org".into()
            })
        );
        let said = elsewhere("chat.other.org", "chat.example.org");
        // Neither signed in nor out can it be used here: nobody is sent to sign out.
        assert!(
            !said.contains("sign out") && said.contains("chat.other.org"),
            "{said}"
        );
        assert_eq!(
            route("kizuna://chat.example.org/settings", None, SCHEME),
            None
        );
    }

    #[test]
    fn a_link_that_waited_for_a_join_is_said_with_its_code() {
        let link = LinkOpened::Invite {
            shown_code: "8XK2-PQ7M-4D9R".into(),
        };
        assert!(waited(&link).contains("8XK2-PQ7M-4D9R"));
        let away = LinkOpened::Elsewhere {
            theirs: "a.org".into(),
            ours: "b.org".into(),
        };
        assert_eq!(waited(&away), elsewhere("a.org", "b.org"));
    }

    #[test]
    fn the_other_channels_scheme_is_not_ours() {
        let base = Some("https://chat.example.org");
        let url = "kizuna-dev://chat.example.org/invite/8XK2-PQ7M-4D9R";
        assert_eq!(route(url, base, SCHEME), None);
        assert!(route(url, base, "kizuna-dev").is_some());
    }
}
