//! Invites (slice 4.2; the sample's `admin.invites`): the workspace's invite links that still
//! work, newest first, with who made each, its uses and when it ends; each copied or revoked
//! from here, and new ones made here ("Create invite": how long it lasts, how many uses, from
//! the workspace kind's defaults).
//!
//! - **Topics:** [`Topic::Access`] (whether the person may manage invites).
//! - **Args:** the list is an answer no store keeps (`directory.fetch_invites`): the page asks
//!   and hands it in.

use std::sync::Arc;

use kizuna_client_core::backend::invites::{EXPIRY_CHOICES, MAX_USES_CHOICES, display_code};
use kizuna_client_core::backend::{Invite, PersonId, WorkspaceId, invite_defaults};
use kizuna_client_engine::{Engine, Topic};

use super::words as w;
use super::{Answer, Loading, May, owns};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::people::times::when;

/// The capability revoking needs.
pub const MANAGE_INVITES: &str = "manage_invites";

/// Which workspace, its invites as the server last said, and the person's calendar and minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitesArgs {
    pub workspace: WorkspaceId,
    pub invites: Answer<Vec<Invite>>,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// An invite's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteRow {
    /// Canonical, for revoking.
    pub code: String,
    /// "ABCD-EFGH-JKMN".
    pub shown: String,
    pub made_by: String,
    /// Who made it (their avatar beside their name).
    pub made_by_person: PersonId,
    /// "4 / 25".
    pub uses: String,
    /// "Never", "tomorrow 09:00".
    pub expires: String,
    /// "Invite ABCD-EFGH-JKMN by Ada Okafor, 4 / 25 uses, expires never".
    pub a11y_label: String,
}

/// The invites page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitesModel {
    pub workspace: WorkspaceId,
    pub state: Loading,
    /// "Invites · 3".
    pub title: String,
    pub rows: Vec<InviteRow>,
    /// Making, copying and revoking invites (Manage invites).
    pub may_revoke: May,
    /// Where a new invite's choices start, as indexes of the "Expires after" and "Max uses"
    /// options (`workspaces::invite_link::{expiry_options, uses_options}`): the workspace
    /// kind's defaults.
    pub defaults: (usize, usize),
}

impl ViewModel for InvitesModel {
    type Args = InvitesArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![Topic::Workspaces, Topic::Access(args.workspace)]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let (state, list) = match &args.invites {
            Answer::Waiting => (Loading::Loading, &[][..]),
            Answer::Failed => (Loading::Failed, &[][..]),
            Answer::Got(list) => (Loading::Ready, list.as_slice()),
        };
        let rows: Vec<InviteRow> = list
            .iter()
            .filter(|i| !i.revoked)
            .map(|i| {
                let shown = display_code(&i.code);
                let expires = i.expires_at_ms.map_or_else(
                    || w::NEVER.to_owned(),
                    |at| when(&args.calendar, at, args.now_ms),
                );
                let uses = i.uses_label();
                InviteRow {
                    a11y_label: format!(
                        "{} {shown} {} {}, {uses} {}, {} {}",
                        w::INVITE,
                        w::BY,
                        i.created_by_name,
                        w::USES,
                        w::EXPIRES,
                        expires.to_lowercase()
                    ),
                    code: i.code.clone(),
                    shown,
                    made_by: i.created_by_name.clone(),
                    made_by_person: i.created_by,
                    uses,
                    expires,
                }
            })
            .collect();
        let defaults = engine.workspaces().get(ws).map_or((0, 0), |w| {
            let (expires, uses) = invite_defaults(w.kind);
            let at = |choices: &[u32], value| choices.iter().position(|&c| c == value);
            (
                at(&EXPIRY_CHOICES, expires).unwrap_or(0),
                at(&MAX_USES_CHOICES, uses).unwrap_or(0),
            )
        });
        Self {
            workspace: ws,
            defaults,
            state,
            title: format!("{} · {}", w::INVITES, rows.len()),
            rows,
            may_revoke: if owns(engine, ws) {
                May::yes()
            } else {
                May::of(engine, ws, MANAGE_INVITES)
            },
        }
    }
}
