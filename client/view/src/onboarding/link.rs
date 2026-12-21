//! Invite links handed to the app from outside (owner decision D10, G78): a `kizuna://` link
//! or the server's https link, opened from a browser or mail. The system hands the app the
//! link (`kizuna_client_core::backend::links::opened` reads it); this says what the join
//! screen does with it: look the code up, or say the invite is for another server.
//!
//! The app talks to one server. An invite made on another one can't be looked up here, so
//! the join screen says whose it is and how to use it, instead of a misleading "no such
//! invite".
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
/// sample, which takes any). `None`: not an invite link (nothing happens but the app coming
/// forward).
#[must_use]
pub fn route(url: &str, base: Option<&str>) -> Option<LinkOpened> {
    let OpenedInvite { host, code } = opened(url)?;
    let ours = base.and_then(host_of);
    Some(match ours {
        Some(ours) if ours != host => LinkOpened::Elsewhere { theirs: host, ours },
        _ => LinkOpened::Invite {
            shown_code: display_code(&code),
        },
    })
}

/// "This invite is for chat.other.org, and Kizuna is connected to chat.example.org. …"
#[must_use]
pub fn elsewhere(theirs: &str, ours: &str) -> String {
    format!(
        "This invite is for {theirs}, and Kizuna is connected to {ours}. To use it, sign out \
         and choose {theirs} as your server."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_this_server_is_looked_up() {
        let base = Some("https://chat.example.org/");
        for url in [
            "kizuna://chat.example.org/invite/8XK2-PQ7M-4D9R",
            "https://chat.example.org/invite/8xk2pq7m4d9r",
        ] {
            assert_eq!(
                route(url, base),
                Some(LinkOpened::Invite {
                    shown_code: "8XK2-PQ7M-4D9R".into()
                }),
                "{url}"
            );
        }
        // The sample takes any server's.
        assert!(matches!(
            route("kizuna://elsewhere.org/invite/8XK2-PQ7M-4D9R", None),
            Some(LinkOpened::Invite { .. })
        ));
    }

    #[test]
    fn another_servers_invite_says_whose_it_is() {
        let opened = route(
            "kizuna://chat.other.org/invite/8XK2-PQ7M-4D9R",
            Some("https://chat.example.org"),
        );
        assert_eq!(
            opened,
            Some(LinkOpened::Elsewhere {
                theirs: "chat.other.org".into(),
                ours: "chat.example.org".into()
            })
        );
        assert!(elsewhere("chat.other.org", "chat.example.org").contains("sign out"));
        assert_eq!(route("kizuna://chat.example.org/settings", None), None);
    }
}
