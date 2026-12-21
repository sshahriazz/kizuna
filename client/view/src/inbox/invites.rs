//! Invites received (G27; catalog slice 4.7: `directory.fetch_my_invites`,
//! `directory.invite_received`, `directory.accept_invite`,
//! `directory.decline_invite`): the personal invites someone sent the
//! person, as the Inbox shows them.
//!
//! - **The Inbox's row** ([`InvitesModel::summary`]): over the
//!   notifications while any invite waits: "Mei Chen invited you to Tea
//!   Circle", or "3 invites to workspaces", with View invites.
//! - **The list** (a wide dialog, docs/04 §10.4 "pickers, invites"): each
//!   invite's workspace tile, name and kind, who invited you, its members
//!   and expiry, then Accept and Decline. Accepting joins (the workspace
//!   opens); declining takes it off the list. Each waits for the server on
//!   its own row and says why if it fails, beside that row.
//! - **The OS notification** ([`notice`]): an invite that arrives while the
//!   app runs is posted through the OS as an alert is
//!   ([`AlertKind::Invite`]); opening it shows the Inbox.
//!
//! - **Topics:** [`Topic::Invitations`].
//!
//! **Not in docs/04 yet** (the copy pass): the row's lines, "View invites",
//! the dialog's title, "Accept", "Decline", the empty and failed lines and
//! what is announced.

use kizuna_client_core::backend::invites::time_left;
use kizuna_client_core::backend::{
    Alert, AlertKind, BackendError, CommandId, DirectoryReply, PersonalInvite, Reply, WorkspaceId,
    WorkspaceKind,
};
use kizuna_client_engine::{DirectoryIntent, Engine, Intent, Outcome, Topic};

use super::notice::Notice;
use crate::ViewModel;
use crate::workspaces::Failure;
use crate::workspaces::failure::sent;

/// The list's title, and the row's button.
pub const TITLE: &str = "Invites";
/// The row's button.
pub const VIEW: &str = "View invites";
/// Join.
pub const ACCEPT: &str = "Accept";
/// Turn it down.
pub const DECLINE: &str = "Decline";
/// Nothing left to answer.
pub const EMPTY: &str = "No invites right now.";
/// The list is on its way.
pub const LOADING: &str = "Loading invites";
/// The list couldn't be fetched.
pub const LOAD_FAILED: &str = "Couldn't load your invites.";
/// Accept answered, but not with the workspace joined: said under the card.
pub const NOT_JOINED: &str = "The server didn't confirm the join. Try again.";
/// What the OS notification's button-less body says.
pub const NOTICE_BODY: &str = "Accept or decline it in your Inbox.";

/// What the invites are read for: now (Unix ms, the host's clock), for "expires in".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvitesArgs {
    pub now_ms: i64,
}

/// One invite, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteRow {
    /// Canonical: what Accept and Decline send.
    pub code: String,
    pub workspace_id: WorkspaceId,
    pub workspace: String,
    /// "Team" or "Community".
    pub kind: &'static str,
    /// "Invited by Mei Chen".
    pub from: String,
    /// "42 members · Expires in 6 days".
    pub facts: String,
    /// What screen readers hear for the row: "Invite to Tea Circle from Mei Chen".
    pub label: String,
}

impl InviteRow {
    /// `invite`, `now_ms` being now.
    #[must_use]
    pub fn of(invite: &PersonalInvite, now_ms: i64) -> Self {
        let members = match invite.member_count {
            1 => "1 member".to_owned(),
            n => format!("{n} members"),
        };
        let expires = match invite.expires_at_ms {
            None => "Never expires".to_owned(),
            Some(at) => time_left(at, now_ms)
                .map_or_else(|| "Expires now".to_owned(), |t| format!("Expires in {t}")),
        };
        let kind = match invite.kind {
            WorkspaceKind::Community => "Community",
            WorkspaceKind::Team => "Team",
        };
        Self {
            code: invite.code.clone(),
            workspace_id: invite.workspace,
            workspace: invite.workspace_name.clone(),
            kind,
            from: format!("Invited by {}", invite.invited_by_name),
            facts: format!("{members} · {expires}"),
            label: format!(
                "Invite to {} from {}",
                invite.workspace_name, invite.invited_by_name
            ),
        }
    }
}

/// The invites as the Inbox shows them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvitesModel {
    /// Newest first.
    pub rows: Vec<InviteRow>,
    /// The Inbox row's line, while any invite waits.
    pub summary: Option<String>,
    /// The server answered since signing in.
    pub loaded: bool,
    /// Why the last fetch failed.
    pub error: Option<String>,
}

impl ViewModel for InvitesModel {
    type Args = InvitesArgs;

    fn topics(_: &Engine, _: &Self::Args) -> Vec<Topic> {
        vec![Topic::Invitations]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.invitations();
        Self {
            rows: store
                .list()
                .iter()
                .map(|i| InviteRow::of(i, args.now_ms))
                .collect(),
            summary: summary(store.list()),
            loaded: store.loaded(),
            error: store.error().map(str::to_owned),
        }
    }
}

/// The Inbox row's line: "Mei Chen invited you to Tea Circle", "3 invites to workspaces";
/// `None` with none.
#[must_use]
pub fn summary(list: &[PersonalInvite]) -> Option<String> {
    match list {
        [] => None,
        [one] => Some(format!(
            "{} invited you to {}",
            one.invited_by_name, one.workspace_name
        )),
        many => Some(format!("{} invites to workspaces", many.len())),
    }
}

/// "Joined Tea Circle." is S12's; this is the decline's.
#[must_use]
pub fn declined(workspace: &str) -> String {
    format!("Declined the invite to {workspace}.")
}

/// The OS notification for `invite`, and the alert this device's half of `should_notify`
/// judges it by (desktop notifications on here, do not disturb not holding it).
#[must_use]
pub fn notice(invite: &PersonalInvite) -> (Alert, Notice) {
    let alert = Alert {
        kind: AlertKind::Invite,
        workspace: Some(invite.workspace),
        channel: None,
        message: None,
        seq: 0,
        actor: Some(invite.invited_by),
        emoji: String::new(),
        text: invite.workspace_name.clone(),
        unreadable: false,
        notification: None,
        created_at_ms: invite.created_at_ms,
        summary: None,
        urgent: false,
    };
    let notice = Notice {
        tag: format!("kizuna-invite-{}", invite.code),
        title: format!(
            "{} invited you to {}",
            invite.invited_by_name, invite.workspace_name
        ),
        body: NOTICE_BODY.to_owned(),
        // Opening it shows the Inbox, where the invite is.
        target: None,
        notification: None,
        read_to: None,
        message: None,
        mark_read: false,
        reply: false,
    };
    (alert, notice)
}

/// Where keys go once the card with `code` is declined, among the cards `codes` (in order):
/// the card after it, else the one before it; `None` when it was the only one (the dialog's ×
/// then).
#[must_use]
pub fn after_decline(codes: &[String], code: &str) -> Option<String> {
    let at = codes.iter().position(|c| c == code)?;
    codes
        .get(at + 1)
        .or_else(|| at.checked_sub(1).and_then(|before| codes.get(before)))
        .cloned()
}

/// Which answer a row is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Accept,
    Decline,
}

/// What a row's answer came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// Joined: open it (its name, to announce).
    Joined(WorkspaceId, String),
    /// Declined: it is off the list (its code, and its workspace's name to announce).
    Declined { code: String, workspace: String },
    /// It failed: the row says why.
    Failed,
}

/// The rows' answers on their way, and the failures they came back with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InviteActions {
    asking: Vec<(CommandId, Act, String, String)>,
    errors: Vec<(String, Failure)>,
}

impl InviteActions {
    /// What `act` on `row` sends; `None` while that row waits already.
    #[must_use]
    pub fn intent(&self, act: Act, row: &InviteRow) -> Option<Intent> {
        if self.busy(&row.code).is_some() {
            return None;
        }
        let code = row.code.clone();
        Some(match act {
            Act::Accept => Intent::AcceptInvite { code },
            Act::Decline => Intent::Directory(DirectoryIntent::DeclineInvite { code }),
        })
    }

    /// `act` on `row` went (or was refused here).
    pub fn sent(&mut self, act: Act, row: &InviteRow, outcome: &Outcome) {
        self.errors.retain(|(c, _)| *c != row.code);
        match sent(outcome) {
            Ok(Some(id)) => {
                self.asking
                    .push((id, act, row.code.clone(), row.workspace.clone()));
            }
            Ok(None) => {}
            Err(failure) => self.errors.push((row.code.clone(), failure)),
        }
    }

    /// What `code`'s row waits for, if anything.
    #[must_use]
    pub fn busy(&self, code: &str) -> Option<Act> {
        self.asking
            .iter()
            .find(|(_, _, c, _)| c == code)
            .map(|(_, act, ..)| *act)
    }

    /// Why `code`'s last answer failed.
    #[must_use]
    pub fn error(&self, code: &str) -> Option<&Failure> {
        self.errors.iter().find(|(c, _)| c == code).map(|(_, f)| f)
    }

    /// Command `id` answered: `None` when it isn't a row's.
    pub fn answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<Answered> {
        let at = self.asking.iter().position(|(asked, ..)| *asked == id)?;
        let (_, act, code, workspace) = self.asking.remove(at);
        Some(match (act, result) {
            (Act::Accept, Ok(Reply::Directory(DirectoryReply::Joined(w)))) => {
                Answered::Joined(w.id, w.name.clone())
            }
            (Act::Decline, Ok(_)) => Answered::Declined { code, workspace },
            (Act::Accept, Ok(_)) => {
                // Not "Joined": nothing opens, so the card says so instead of going quiet.
                let failure = Failure {
                    text: NOT_JOINED.to_owned(),
                    retry: true,
                    invalid: false,
                };
                self.errors.push((code, failure));
                Answered::Failed
            }
            (_, Err(error)) => {
                self.errors.push((code, Failure::of(error)));
                Answered::Failed
            }
        })
    }
}
