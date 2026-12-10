//! The audit log (C25; slices 3.5 and 10.5) as the server reads it
//! (`apps/kizuna/src/workspaces/audit.rs`, `audit_log.rs`): the person's
//! own security activity from the last 90 days, or a workspace's log for
//! whoever may view it (`view_audit_log`, by the access model), checked
//! in the server's order, newest first a page at a time with a total.
//! Reading a workspace's log watches it: its new entries are pushed here,
//! as the server's live log pushes them. A channel renamed or slowed is
//! written to its workspace's log ([`MockBackend::log_channel_change`]);
//! signing in elsewhere to the person's activity, announced
//! ([`MockBackend::sign_in_elsewhere`]).

use kizuna_contract_audit as audit_wire;

use super::{DAY_MS, Records};
use crate::backend::audit::{
    AuditChange, AuditPage, AuditQuery, AuditTarget, SecurityKind, limits,
};
use crate::backend::messaging::limits::MALFORMED;
use crate::backend::{
    ApiError, AuditCommand, AuditEntry, AuditReply, ChannelId, CompliancePush, DeviceSession, Push,
    WorkspaceId,
};
use crate::mock::ME_ID;
use crate::mock_backend::MockBackend;
use crate::mock_backend::directory::{forbidden, invalid};
use crate::mock_backend::keeping::page_size;
use crate::mock_backend::messaging::new_id;
use crate::time::Moment;

impl Records {
    /// The person's own activity begins with a sign-in on each of their
    /// devices, when it was last seen.
    fn seed(&mut self, sessions: &[DeviceSession], rng: &mut fastrand::Rng) {
        if std::mem::replace(&mut self.seeded, true) {
            return;
        }
        for s in sessions.iter().rev() {
            let mut entry = AuditEntry::new(new_id(rng), s.last_seen_at_ms, audit_wire::SIGNED_IN);
            entry.kind = Some(SecurityKind::SignIn);
            s.device_name.clone_into(&mut entry.device);
            s.place.clone_into(&mut entry.place);
            entry.session = Some(s.id);
            self.own.push(entry);
        }
    }
}

impl MockBackend {
    /// An audit command's answer.
    pub(in crate::mock_backend) fn serve_audit(
        &mut self,
        command: &AuditCommand,
    ) -> Result<AuditReply, ApiError> {
        match command {
            AuditCommand::FetchAuditEvents(query) => self.audit_page(query).map(AuditReply::Events),
        }
    }

    /// `audit.fetch_audit_events`, checked in the server's order: a
    /// workspace's filters, the cursor, then View audit log there.
    fn audit_page(&mut self, query: &AuditQuery) -> Result<AuditPage, ApiError> {
        query.check().map_err(invalid)?;
        if query.before.is_some_and(|c| c.occurred_at_ms <= 0) {
            return Err(invalid(MALFORMED));
        }
        let workspace = query.workspace_of();
        if let Some(w) = workspace
            && !self
                .workspaces
                .iter()
                .any(|x| x.id == w && self.views_audit_log(x, ME_ID))
        {
            return Err(forbidden(limits::NO_AUDIT_LOG));
        }
        let since = self.now_ms - i64::from(limits::SECURITY_DAYS) * DAY_MS;
        let mut rows: Vec<&AuditEntry> = match workspace {
            None => self
                .own()
                .iter()
                .filter(|e| e.occurred_at_ms > since && query.admits(e))
                .collect(),
            Some(w) => self
                .records
                .log
                .iter()
                .filter(|(at, e)| *at == w && query.admits(e))
                .map(|(_, e)| e)
                .collect(),
        };
        rows.sort_by_key(|e| std::cmp::Reverse((e.occurred_at_ms, e.id)));
        let cap = usize::try_from(limits::AUDIT_TOTAL_CAP).unwrap_or(usize::MAX);
        let total = u32::try_from(rows.len().min(cap)).unwrap_or(u32::MAX);
        let size = page_size(
            query.limit,
            limits::AUDIT_PAGE_DEFAULT,
            limits::AUDIT_PAGE_MAX,
        );
        let mut entries: Vec<AuditEntry> = rows
            .into_iter()
            .filter(|e| {
                query
                    .before
                    .is_none_or(|c| (e.occurred_at_ms, e.id) < (c.occurred_at_ms, c.id))
            })
            .take(size + 1)
            .cloned()
            .collect();
        let more = entries.len() > size;
        entries.truncate(size);
        self.records.watching = workspace;
        Ok(AuditPage {
            entries,
            more,
            total,
        })
    }

    /// The person's own activity (seeded the first time).
    pub(super) fn own(&mut self) -> &mut Vec<AuditEntry> {
        let sessions = self.sessions();
        self.records.seed(&sessions, &mut self.rng);
        &mut self.records.own
    }

    /// `channel` of `workspace` changed from `was` to `now` (name, topic,
    /// slow mode): in the log, as the server writes it, a rename or new
    /// topic with the fields that changed, and slow mode on its own.
    pub(in crate::mock_backend) fn log_channel_change(
        &mut self,
        workspace: WorkspaceId,
        channel: ChannelId,
        was: (&str, &str, u32),
        now: (&str, &str, u32),
    ) {
        let changes: Vec<AuditChange> = [("name", was.0, now.0), ("topic", was.1, now.1)]
            .into_iter()
            .filter(|(_, before, after)| before != after)
            .map(|(field, before, after)| change(field, before, after))
            .collect();
        let target = AuditTarget::Channel(channel);
        if !changes.is_empty() {
            let action = audit_wire::CHANNEL_UPDATED;
            self.audit_entry(workspace, action, target.clone(), now.0, changes);
        }
        if was.2 != now.2 {
            let slowed = change("slowmode_seconds", &was.2.to_string(), &now.2.to_string());
            let action = audit_wire::SLOW_MODE_CHANGED;
            self.audit_entry(workspace, action, target, now.0, vec![slowed]);
        }
    }

    /// An entry by the mock person in `workspace`'s log, pushed when this
    /// connection watches it (after the command's reply).
    fn audit_entry(
        &mut self,
        workspace: WorkspaceId,
        action: &str,
        target: AuditTarget,
        label: &str,
        changes: Vec<AuditChange>,
    ) {
        let mut entry = AuditEntry::new(new_id(&mut self.rng), self.now_ms, action);
        entry.actor = Some(ME_ID);
        entry.target = Some(target);
        label.clone_into(&mut entry.target_label);
        entry.changes = changes;
        entry.chain_verified = true;
        if self.records.watching == Some(workspace) {
            let push = CompliancePush::AuditRecorded(Box::new(entry.clone()));
            self.fresh.push(Push::Compliance(push));
        }
        self.records.log.push((workspace, entry));
    }

    /// Tests (C25): the person signs in on another of their devices: a
    /// sign-in in their activity, which this session hears at once (the
    /// server tells every session but the new one). The entry; `None`
    /// when they have no other device.
    pub fn sign_in_elsewhere(&mut self) -> Option<AuditEntry> {
        let other = self.sessions().into_iter().find(|s| !s.is_current)?;
        let at = self.now_ms;
        let mut entry = AuditEntry::new(new_id(&mut self.rng), at, audit_wire::SIGNED_IN);
        entry.kind = Some(SecurityKind::SignIn);
        entry.device = other.device_name;
        entry.place = other.place;
        entry.session = Some(other.id);
        self.own().push(entry.clone());
        let push = CompliancePush::AuditRecorded(Box::new(entry.clone()));
        self.pushes.push((Moment::ZERO, Push::Compliance(push)));
        Some(entry)
    }
}

fn change(field: &str, before: &str, after: &str) -> AuditChange {
    AuditChange {
        field: field.to_owned(),
        before: before.to_owned(),
        after: after.to_owned(),
    }
}
