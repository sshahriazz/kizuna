//! The invite dialog's link (docs/04 §9.9 "Dialogs in v2: invite people
//! (a copy field…)", §9.3 "Copy field"; catalog slice 4.2): the workspace's
//! link to share, how long it lasts and how many may use it, made, reused
//! and revoked.
//!
//! Invite links are answers, not a store: nothing pushes them, and only
//! this dialog shows them. So this is the dialog's own state, driven by the
//! host: it asks for an intent ([`InviteLink::intent`]), sends it, hands
//! back what sending came to ([`InviteLink::sent`]) and then the reply
//! ([`InviteLink::answered`]). Plain data, no clock: the time comes in.
//!
//! - **Opening** fetches the workspace's links and reuses your newest one
//!   that still works; with none, "Create link" makes one with the choices
//!   shown (the kind's defaults: a team 7 days and 25 uses, a community 7
//!   days and no limit).
//! - **Other choices** make "Create new link"; the old link keeps working
//!   until revoked.
//! - **Revoke link** asks first, in place; once revoked the link is gone
//!   and "Create link" makes another.

use kizuna_client_core::backend::invites::{
    EXPIRY_CHOICES, MAX_USES_CHOICES, display_code, expiry_label, invite_link, max_uses_label,
    time_left,
};
use kizuna_client_core::backend::{
    BackendError, CommandId, DirectoryReply, Invite, PersonId, Reply, WorkspaceId, WorkspaceKind,
    invite_defaults,
};
use kizuna_client_engine::{Intent, Outcome};

use super::failure::{Failure, sent};

/// The copy field's name (§9.3: "an invite link").
pub const LINK: &str = "Invite link";
/// Its name where the server's address isn't known (the simulation).
/// Not in docs/04 yet.
pub const CODE: &str = "Invite code";
/// The selects (v1's invite modal).
pub const EXPIRES_AFTER: &str = "Expires after";
pub const MAX_USES: &str = "Max uses";
/// The buttons. Not in docs/04 yet (v1's invite modal).
pub const CREATE: &str = "Create link";
pub const CREATE_NEW: &str = "Create new link";
pub const REVOKE: &str = "Revoke link";
pub const KEEP: &str = "Keep link";
/// While the links are fetched. Not in docs/04 yet.
pub const LOADING: &str = "Looking for your invite link…";
/// Asking before revoking. Not in docs/04 yet.
pub const REVOKE_QUESTION: &str = "Revoke this link? Nobody can join with it after that.";
/// After revoking. Not in docs/04 yet.
pub const REVOKED: &str = "That link no longer works. Create a new one to share.";
/// Before a link is made, then [`lasts`]. Not in docs/04 yet (v1's).
pub const NO_LINK: &str = "Create the link, then share it.";
/// The choices differ from the link's, then [`lasts`]. Not in docs/04 yet.
pub const NEW_CHOICES: &str = "Create a new link to use these choices.";
/// A link is ready. Not in docs/04 yet (v1's dialog).
pub const ANYONE: &str = "Anyone with the link can join.";

/// What the dialog asks the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The workspace's links (on opening, and Try again).
    Fetch,
    /// A new link with the choices shown.
    Create,
    /// Stop the link shown.
    Revoke,
}

/// "It expires after 7 days or 25 uses, whichever comes first." (v1's
/// words). Not in docs/04 yet.
#[must_use]
pub fn lasts(expires_in_s: u32, max_uses: u32) -> String {
    let after = expiry_label(expires_in_s).to_lowercase();
    let uses = max_uses_label(max_uses).to_lowercase();
    match (expires_in_s, max_uses) {
        (0, 0) => "It never expires and has no use limit.".to_owned(),
        (_, 0) => format!("It expires after {after}."),
        (0, _) => format!("It never expires and stops after {uses}."),
        _ => format!("It expires after {after} or {uses}, whichever comes first."),
    }
}

/// The link's line under the field: "Expires in 6 days · 4 / 25 uses".
/// Not in docs/04 yet.
#[must_use]
pub fn detail(invite: &Invite, now_ms: i64) -> String {
    let expires = match invite.expires_at_ms {
        None => "Never expires".to_owned(),
        Some(at) => time_left(at, now_ms)
            .map_or_else(|| "Expired".to_owned(), |left| format!("Expires in {left}")),
    };
    format!("{expires} · {} uses", invite.uses_label())
}

/// Whether `invite` still lets people in at `now_ms`.
#[must_use]
pub fn works(invite: &Invite, now_ms: i64) -> bool {
    !invite.revoked
        && invite.expires_at_ms.is_none_or(|at| at > now_ms)
        && invite.max_uses.is_none_or(|max| invite.uses < max)
}

/// The dialog's link, its choices and what is on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteLink {
    workspace: WorkspaceId,
    me: Option<PersonId>,
    /// The choices shown, as indexes into the contract's lists.
    expiry: usize,
    uses: usize,
    /// The link shown, and the choices it goes with: those it was made
    /// with (for a link reused on opening, read off the link; those shown
    /// then when it has choices the selects don't offer). Other choices
    /// offer "Create new link".
    link: Option<(Invite, (usize, usize))>,
    /// The asks on their way, each with its command (G134: more than one at a time).
    asking: Vec<(CommandId, Ask)>,
    /// The links were fetched once (reused or not).
    looked: bool,
    confirming: bool,
    revoked: bool,
    failure: Option<(Ask, Failure)>,
}

/// What the dialog shows of the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteLinkView {
    /// The copy field's value and name ([`LINK`], or [`CODE`]).
    pub value: Option<String>,
    pub label: &'static str,
    /// Under it: how long it has left and its uses ([`detail`]).
    pub detail: Option<String>,
    /// What the dialog says about it now.
    pub status: String,
    /// The selects' choices, as indexes of [`expiry_options`] and
    /// [`uses_options`].
    pub expiry: usize,
    pub uses: usize,
    /// The create button's words, while one is needed.
    pub create: Option<&'static str>,
    /// What is on its way (each one's button loads).
    pub busy: Vec<Ask>,
    pub can_revoke: bool,
    /// Revoke asked first: the question shows with Revoke and Keep.
    pub confirming: bool,
    /// The last ask failed (Try again asks it again when `retry`).
    pub failure: Option<(Ask, Failure)>,
}

/// The "Expires after" options' words, in the contract's order.
#[must_use]
pub fn expiry_options() -> Vec<String> {
    EXPIRY_CHOICES.iter().map(|&s| expiry_label(s)).collect()
}

/// The "Max uses" options' words.
#[must_use]
pub fn uses_options() -> Vec<String> {
    MAX_USES_CHOICES
        .iter()
        .map(|&n| max_uses_label(n))
        .collect()
}

fn index_of(choices: &[u32], value: u32) -> usize {
    choices.iter().position(|&c| c == value).unwrap_or(0)
}

/// The choices `invite` was made with, as indexes, when they are ones the
/// selects offer: its lifetime (to the nearest second) and its use limit.
fn choices_of(invite: &Invite) -> Option<(usize, usize)> {
    let expires_in_s = match invite.expires_at_ms {
        None => 0,
        Some(at) => {
            let seconds = (at - invite.created_at_ms + 500).div_euclid(1000);
            u32::try_from(seconds).ok().filter(|&s| s > 0)?
        }
    };
    let expiry = EXPIRY_CHOICES.iter().position(|&c| c == expires_in_s)?;
    let uses = MAX_USES_CHOICES
        .iter()
        .position(|&c| c == invite.max_uses.unwrap_or(0))?;
    Some((expiry, uses))
}

impl InviteLink {
    /// The dialog opening on `workspace` (of `kind`), for `me`: the
    /// choices start at the kind's defaults. Send [`Ask::Fetch`] next.
    #[must_use]
    pub fn new(workspace: WorkspaceId, kind: WorkspaceKind, me: Option<PersonId>) -> Self {
        let (expires, uses) = invite_defaults(kind);
        Self {
            workspace,
            me,
            expiry: index_of(&EXPIRY_CHOICES, expires),
            uses: index_of(&MAX_USES_CHOICES, uses),
            link: None,
            asking: Vec::new(),
            looked: false,
            confirming: false,
            revoked: false,
            failure: None,
        }
    }

    /// The intent for `ask` now; none while the same ask is on its way
    /// (a second press would drop the first one's answer).
    #[must_use]
    pub fn intent(&self, ask: Ask) -> Option<Intent> {
        if self.asking.iter().any(|&(_, asked)| asked == ask) {
            return None;
        }
        let workspace = self.workspace;
        match ask {
            Ask::Fetch => Some(Intent::FetchInvites { workspace }),
            Ask::Create => Some(Intent::CreateInvite {
                workspace,
                expires_in_s: EXPIRY_CHOICES.get(self.expiry).copied().unwrap_or(0),
                max_uses: MAX_USES_CHOICES.get(self.uses).copied().unwrap_or(0),
            }),
            Ask::Revoke => self.link.as_ref().map(|(invite, _)| Intent::RevokeInvite {
                workspace,
                code: invite.code.clone(),
            }),
        }
    }

    /// `ask`'s intent was sent and came to `outcome`. A revoke on its way
    /// keeps the question up, its Revoke button busy, until answered.
    pub fn sent(&mut self, ask: Ask, outcome: &Outcome) {
        let sent = sent(outcome);
        self.confirming &= ask == Ask::Revoke && matches!(sent, Ok(Some(_)));
        match sent {
            Ok(Some(id)) => {
                self.asking.push((id, ask));
                self.failure = None;
            }
            Ok(None) => {}
            Err(failure) => self.failure = Some((ask, failure)),
        }
    }

    /// Whether command `id` is one this waits for.
    #[must_use]
    pub fn waits_for(&self, id: CommandId) -> bool {
        self.asking.iter().any(|&(asked, _)| asked == id)
    }

    /// What command `id` asks, while this waits for it.
    #[must_use]
    pub fn asked(&self, id: CommandId) -> Option<Ask> {
        self.asking
            .iter()
            .find_map(|&(asked, ask)| (asked == id).then_some(ask))
    }

    /// Command `id` was answered `result` at `now_ms`; true if anything
    /// changed.
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now_ms: i64,
    ) -> bool {
        let Some(at) = self.asking.iter().position(|&(asked, _)| asked == id) else {
            return false;
        };
        let (_, ask) = self.asking.remove(at);
        if ask == Ask::Revoke {
            self.confirming = false;
        }
        match result {
            Ok(Reply::Directory(DirectoryReply::Invites(list))) => {
                self.looked = true;
                // The newest of yours that still works (the list's order
                // isn't promised); the selects show its own choices. A link
                // made while the list was on its way stays if it has none.
                let found = list
                    .iter()
                    .filter(|i| self.me.is_some_and(|me| i.created_by == me))
                    .filter(|i| works(i, now_ms))
                    .max_by_key(|i| i.created_at_ms)
                    .map(|i| {
                        let made = choices_of(i).unwrap_or((self.expiry, self.uses));
                        (self.expiry, self.uses) = made;
                        (i.clone(), made)
                    });
                self.link = found.or_else(|| self.link.take());
            }
            Ok(Reply::Directory(DirectoryReply::Invite(invite))) if invite.revoked => {
                self.link = None;
                self.revoked = true;
            }
            Ok(Reply::Directory(DirectoryReply::Invite(invite))) => {
                self.looked = true;
                self.revoked = false;
                self.link = Some((invite.clone(), (self.expiry, self.uses)));
            }
            Ok(_) => {}
            Err(error) => self.failure = Some((ask, Failure::of(error))),
        }
        true
    }

    /// "Expires after" set to option `index`.
    pub fn choose_expiry(&mut self, index: usize) {
        if index < EXPIRY_CHOICES.len() {
            self.expiry = index;
        }
    }

    /// "Max uses" set to option `index`.
    pub fn choose_uses(&mut self, index: usize) {
        if index < MAX_USES_CHOICES.len() {
            self.uses = index;
        }
    }

    /// Revoke link pressed (`true`: ask first) or the question answered
    /// Keep (`false`).
    pub fn confirm_revoke(&mut self, asking: bool) {
        self.confirming = asking && self.link.is_some();
    }

    /// The link shown (tests, the host's announcements).
    #[must_use]
    pub fn invite(&self) -> Option<&Invite> {
        self.link.as_ref().map(|(invite, _)| invite)
    }

    /// What the dialog shows, the server at `server` (its base URL; `None`
    /// in the simulation: the code alone), at `now_ms`.
    #[must_use]
    pub fn view(&self, server: Option<&str>, now_ms: i64) -> InviteLinkView {
        let busy = self.asking.iter().map(|&(_, ask)| ask).collect();
        let choices = (self.expiry, self.uses);
        let chosen = lasts(
            EXPIRY_CHOICES.get(self.expiry).copied().unwrap_or(0),
            MAX_USES_CHOICES.get(self.uses).copied().unwrap_or(0),
        );
        // A link that stopped working while open counts as none.
        let link = self.link.as_ref().filter(|(i, _)| works(i, now_ms));
        let (value, label) = match (link, server) {
            (Some((invite, _)), Some(server)) => (Some(invite_link(server, &invite.code)), LINK),
            (Some((invite, _)), None) => (Some(display_code(&invite.code)), CODE),
            (None, _) => (None, LINK),
        };
        let create = match link {
            _ if !self.looked => None,
            None => Some(CREATE),
            Some((_, made)) if *made == choices => None,
            Some(_) => Some(CREATE_NEW),
        };
        let status = match link {
            _ if self.confirming => REVOKE_QUESTION.to_owned(),
            // A failed fetch says so in its own words, with Try again.
            _ if !self.looked && self.failure.is_some() => String::new(),
            _ if !self.looked => LOADING.to_owned(),
            None if self.revoked => REVOKED.to_owned(),
            None => format!("{NO_LINK} {chosen}"),
            Some((_, made)) if *made != choices => format!("{NEW_CHOICES} {chosen}"),
            Some(_) => ANYONE.to_owned(),
        };
        InviteLinkView {
            value,
            label,
            detail: link.map(|(i, _)| detail(i, now_ms)),
            status,
            expiry: self.expiry,
            uses: self.uses,
            create,
            busy,
            can_revoke: link.is_some(),
            confirming: self.confirming,
            failure: self.failure.clone(),
        }
    }
}
