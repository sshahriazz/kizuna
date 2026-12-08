//! The workspace audit log (slice 10.5; docs/02 §9.39): what admins and
//! moderators did there, written in the transaction that makes the change
//! and read back by those with `view_audit_log`.
//!
//! - **Writing** ([`Logged`]): each admin action builds its entry (the
//!   contract's action, its target with the target's name as it is now,
//!   the fields it changed before → after, the reason given) and writes
//!   it with [`Logged::write`] in its own transaction, before the commit.
//!   The change and its entry commit together or not at all; a change
//!   that changes nothing writes no entry.
//! - **Reading** (`audit.fetch_audit_events` with a `workspace_id`): by
//!   actor, action and time, newest first, keyset pages, each entry
//!   checked against its hash chain as it is read
//!   ([`kizuna_module_audit::Audit::workspace_events`]).

use kizuna_contract_audit as contract;
use kizuna_contract_authz::Capability;
use kizuna_module_access::{AutomodRow, Change, Level, RoleRow, Who, outbox};
use kizuna_module_audit::{ActorKind, Audit, Cursor, Entry, Filter, NewEvent, Outcome, Source};
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

/// What an entry is about.
pub(super) const PERSON: &str = "person";
pub(super) const ROLE: &str = "role";
pub(super) const CHANNEL: &str = "channel";
pub(super) const WORKSPACE: &str = "workspace";

/// A workspace admin action, to write in its change's transaction.
#[derive(Debug, Clone)]
pub(super) struct Logged {
    workspace: Uuid,
    actor: Uuid,
    action: &'static str,
    target: Option<(&'static str, Uuid)>,
    label: String,
    changes: Vec<(&'static str, String, String)>,
    reason: String,
}

/// The facts an entry keeps as JSON.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Facts {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changes: Vec<(String, String, String)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    reason: String,
}

impl Logged {
    /// `actor` did `action` (one of the contract's workspace actions) in
    /// `workspace`.
    pub(super) fn new(workspace: Uuid, actor: Uuid, action: &'static str) -> Self {
        debug_assert!(
            contract::is_workspace_action(action),
            "{action} isn't listed"
        );
        Self {
            workspace,
            actor,
            action,
            target: None,
            label: String::new(),
            changes: Vec::new(),
            reason: String::new(),
        }
    }

    /// To `id`, a `kind`, called `label` now.
    pub(super) fn on(mut self, kind: &'static str, id: Uuid, label: impl Into<String>) -> Self {
        self.target = Some((kind, id));
        self.label = label.into();
        self
    }

    /// Called `label`, with no target to link (an invite: its code's
    /// last characters).
    pub(super) fn named(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// `field` went from `before` to `after` (kept whether or not they
    /// differ: a new value, say).
    pub(super) fn set(
        mut self,
        field: &'static str,
        before: impl Into<String>,
        after: impl Into<String>,
    ) -> Self {
        debug_assert!(
            contract::fields_of(self.action).contains(&field),
            "{field} isn't one of {}'s fields",
            self.action
        );
        self.changes.push((field, before.into(), after.into()));
        self
    }

    /// `field` went from `before` to `after`, if it changed.
    pub(super) fn changed(
        self,
        field: &'static str,
        before: impl Into<String>,
        after: impl Into<String>,
    ) -> Self {
        let (before, after) = (before.into(), after.into());
        if before == after {
            self
        } else {
            self.set(field, before, after)
        }
    }

    /// Why, as the moderator wrote it.
    pub(super) fn because(mut self, reason: &str) -> Self {
        reason.trim().clone_into(&mut self.reason);
        self
    }

    /// Whether any field changed.
    pub(super) fn changes_anything(&self) -> bool {
        !self.changes.is_empty()
    }

    fn details(&self) -> String {
        let facts = Facts {
            label: self.label.clone(),
            changes: self
                .changes
                .iter()
                .map(|(f, b, a)| ((*f).to_owned(), b.clone(), a.clone()))
                .collect(),
            reason: self.reason.clone(),
        };
        serde_json::to_string(&facts).unwrap_or_else(|_| "{}".into())
    }

    /// Writes it in the caller's transaction (`conn`), before the change
    /// commits.
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the change rolls back too).
    pub(super) async fn write(&self, conn: &mut PgConnection) -> Result<(), Error> {
        let details = self.details();
        Audit::record(
            conn,
            &NewEvent {
                occurred_at: None,
                actor: Some(self.actor),
                actor_kind: ActorKind::Human,
                workspace: Some(self.workspace),
                action: self.action,
                target: self.target,
                outcome: Outcome::Success,
                source: Source::Kizuna,
                external_id: None,
                count: 1,
                details: &details,
                ip: None,
                user_agent: None,
            },
        )
        .await
        .map_err(unavailable)?;
        Ok(())
    }
}

/// A time as the log keeps it: Unix milliseconds, empty for none.
pub(super) fn ms(at: Option<i64>) -> String {
    at.map(|t| t.to_string()).unwrap_or_default()
}

/// A colour as the log keeps it: `#rrggbb`, empty for none.
pub(super) fn colour(c: Option<i32>) -> String {
    c.map(|c| format!("#{c:06x}")).unwrap_or_default()
}

/// A yes or no as the log keeps it.
pub(super) fn flag(b: bool) -> String {
    if b { "true" } else { "false" }.to_owned()
}

/// A channel access level as the log keeps it (empty: none).
pub(super) fn level_name(level: Option<Level>) -> String {
    match level {
        Some(Level::See) => "see",
        Some(Level::Post) => "post",
        Some(Level::Manage) => "manage",
        None => "",
    }
    .to_owned()
}

/// `role.created`, with each value it starts with.
pub(super) fn role_created(workspace: Uuid, actor: Uuid, r: &RoleRow) -> Logged {
    Logged::new(workspace, actor, contract::ROLE_CREATED)
        .on(ROLE, r.id, r.name.clone())
        .set("name", "", r.name.clone())
        .set("colour", "", colour(r.color))
        .set("hoist", "", flag(r.hoist))
        .set("mentionable", "", flag(r.mentionable))
}

/// `role.updated`, with what changed.
pub(super) fn role_updated(workspace: Uuid, actor: Uuid, was: &RoleRow, now: &RoleRow) -> Logged {
    Logged::new(workspace, actor, contract::ROLE_UPDATED)
        .on(ROLE, now.id, now.name.clone())
        .changed("name", was.name.clone(), now.name.clone())
        .changed("colour", colour(was.color), colour(now.color))
        .changed("hoist", flag(was.hoist), flag(now.hoist))
        .changed("mentionable", flag(was.mentionable), flag(now.mentionable))
}

/// `role.reordered`: the roles (most senior first) as they were and as
/// they are.
pub(super) fn roles_reordered(
    workspace: Uuid,
    actor: Uuid,
    was: &[RoleRow],
    order: &[Uuid],
) -> Logged {
    let name = |id: &Uuid| {
        was.iter()
            .find(|r| r.id == *id)
            .map_or_else(String::new, |r| r.name.clone())
    };
    let before: Vec<String> = was.iter().map(|r| r.name.clone()).collect();
    let after: Vec<String> = order.iter().map(name).collect();
    Logged::new(workspace, actor, contract::ROLES_REORDERED).changed(
        "order",
        before.join(", "),
        after.join(", "),
    )
}

/// `automod.updated`, with what changed (the word list by its length: the
/// words stay out of the log).
pub(super) fn automod_updated(
    workspace: Uuid,
    actor: Uuid,
    was: &AutomodRow,
    now: &AutomodRow,
) -> Logged {
    Logged::new(workspace, actor, contract::AUTOMOD_UPDATED)
        .on(WORKSPACE, workspace, "")
        .changed("block_links", flag(was.block_links), flag(now.block_links))
        .changed(
            "new_member_minutes",
            was.new_member_minutes.to_string(),
            now.new_member_minutes.to_string(),
        )
        .changed("word_filter", flag(was.word_filter), flag(now.word_filter))
        .changed(
            "word_count",
            was.words.len().to_string(),
            now.words.len().to_string(),
        )
}

/// `entry` as the contract shows it.
pub(super) fn event_of(entry: &Entry) -> contract::AuditEvent {
    let facts: Facts = serde_json::from_str(&entry.details).unwrap_or_default();
    contract::AuditEvent {
        id: entry.id.as_bytes().to_vec(),
        occurred_at_ms: entry.occurred_at_ms,
        action: entry.action.clone(),
        source: contract::Source::Kizuna.into(),
        count: 1,
        actor_id: entry
            .actor
            .map(|a| a.as_bytes().to_vec())
            .unwrap_or_default(),
        target_kind: entry.target_kind.clone().unwrap_or_default(),
        target_id: entry
            .target
            .map(|t| t.as_bytes().to_vec())
            .unwrap_or_default(),
        target_label: facts.label,
        changes: facts
            .changes
            .into_iter()
            .map(|(field, before, after)| contract::Change {
                field,
                before,
                after,
            })
            .collect(),
        reason: facts.reason,
        chain_verified: entry.verified,
        ..contract::AuditEvent::default()
    }
}

fn optional_id(raw: &[u8]) -> Result<Option<Uuid>, Error> {
    if raw.is_empty() {
        return Ok(None);
    }
    Uuid::from_slice(raw)
        .map(Some)
        .map_err(|_| Error::Invalid(MALFORMED.into()))
}

impl Workspaces {
    /// `person`'s username now, for an entry's label (empty when unknown).
    pub(super) async fn person_label(&self, person: Uuid) -> String {
        match self.identity.store().profiles(&[person]).await {
            Ok(found) => found
                .into_iter()
                .next()
                .map(|p| p.username)
                .unwrap_or_default(),
            Err(e) => {
                tracing::warn!(error = %e, "an audit label couldn't be read");
                String::new()
            }
        }
    }

    /// `channel`'s name now, for an entry (empty when unknown: a thread,
    /// or archived).
    pub(super) async fn channel_label(&self, channel: Uuid) -> String {
        match self.conversation.names(&[channel]).await {
            Ok(mut found) => found.remove(&channel).unwrap_or_default(),
            Err(e) => {
                tracing::warn!(error = %e, "an audit label couldn't be read");
                String::new()
            }
        }
    }

    /// Writes `entry` (when there is one), then access's relationship
    /// `changes` to the outbox, and commits `tx`; the relationships go to
    /// access after.
    ///
    /// # Errors
    /// `Unavailable` when the database fails (nothing is kept).
    pub(super) async fn commit_logged(
        &self,
        mut tx: Transaction<'_, Postgres>,
        workspace: Uuid,
        changes: &[Change],
        entry: Option<&Logged>,
    ) -> Result<(), Error> {
        if let Some(entry) = entry {
            entry.write(&mut tx).await?;
        }
        let pending = outbox::record(&mut tx, workspace, changes)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        Ok(())
    }

    /// `who`'s name now, for an entry: a role's name or a person's
    /// username (empty when unknown).
    pub(super) async fn who_label(&self, who: Who) -> String {
        match who {
            Who::Person(p) => self.person_label(p).await,
            Who::Role(r) => match self.access.store().role(r).await {
                Ok(found) => found.map(|(_, role)| role.name).unwrap_or_default(),
                Err(e) => {
                    tracing::warn!(error = %e, "an audit label couldn't be read");
                    String::new()
                }
            },
        }
    }

    /// A page of `workspace`'s log for `principal` (view_audit_log there).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, an unknown action, a range that ends
    /// before it starts or half a cursor; `Forbidden` (`NO_AUDIT_LOG`)
    /// without view_audit_log; `Unavailable` when the database fails.
    pub(super) async fn workspace_log(
        &self,
        principal: Uuid,
        workspace: Uuid,
        asked: &contract::FetchAuditEvents,
    ) -> Result<contract::AuditEvents, Error> {
        if asked.actions.len() > contract::ACTIONS_FILTER_MAX
            || !asked
                .actions
                .iter()
                .all(|a| contract::is_workspace_action(a))
        {
            return Err(Error::Invalid(contract::UNKNOWN_ACTION.into()));
        }
        let since = (asked.since_ms > 0).then_some(asked.since_ms);
        let until = (asked.until_ms > 0).then_some(asked.until_ms);
        if let (Some(s), Some(u)) = (since, until)
            && u <= s
        {
            return Err(Error::Invalid(contract::BAD_RANGE.into()));
        }
        let actor = optional_id(&asked.actor_id)?;
        let before = match (asked.before_ms, optional_id(&asked.before_id)?) {
            (0, None) => None,
            (ms, Some(id)) if ms > 0 => Some(Cursor {
                occurred_at_ms: ms,
                id,
            }),
            _ => return Err(Error::Invalid(MALFORMED.into())),
        };
        if !self
            .may(principal, workspace, Capability::ViewAuditLog)
            .await
        {
            return Err(Error::Forbidden(contract::NO_AUDIT_LOG));
        }
        let all: Vec<&str> = contract::WORKSPACE_ACTIONS
            .iter()
            .map(|(a, _)| *a)
            .collect();
        let actions: Vec<&str> = if asked.actions.is_empty() {
            all
        } else {
            asked.actions.iter().map(String::as_str).collect()
        };
        let limit = match asked.limit {
            0 => contract::AUDIT_PAGE_DEFAULT,
            n => n.min(contract::AUDIT_PAGE_MAX),
        };
        let filter = Filter {
            actor,
            actions: &actions,
            since_ms: since,
            until_ms: until,
        };
        let (mut rows, total) = self
            .audit
            .workspace_events(
                workspace,
                &filter,
                before,
                i64::from(limit) + 1,
                i64::from(contract::AUDIT_TOTAL_CAP),
            )
            .await
            .map_err(unavailable)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        if let Some(bad) = rows.iter().find(|r| !r.verified) {
            tracing::error!(%workspace, entry = %bad.id, "an audit entry doesn't match its hash chain");
        }
        Ok(contract::AuditEvents {
            events: rows.iter().map(event_of).collect(),
            more,
            total: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
#[path = "audit_log_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "audit_log_more_tests.rs"]
mod more_tests;
