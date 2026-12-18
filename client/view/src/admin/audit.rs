//! The audit log (slice 10.5; the sample's `admin.audit-log`): what admins and moderators did
//! in the workspace, newest first, filtered by who and what; each entry opens to the fields it
//! changed (before and after) and the reason given. New entries arrive live while it shows.
//!
//! The engine keeps one log at a time (security activity or a workspace's); this model shows
//! it only while it is this workspace's.
//!
//! - **Topics:** [`Topic::AuditLog`] (the entries, loading, failure), [`Topic::People`] (the
//!   actors' names), [`Topic::Access`] (whether the person may read it).

use std::sync::Arc;

use kizuna_client_core::backend::audit::limits::WORKSPACE_ACTIONS;
use kizuna_client_core::backend::audit::{AuditEntry, AuditScope};
use kizuna_client_core::backend::{AuditEntryId, PersonId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::words as w;
use super::{Loading, May, name_of, owns};
use crate::ViewModel;
use crate::channel::Calendar;

/// The capability reading it needs.
pub const VIEW_AUDIT_LOG: &str = "view_audit_log";

/// Which workspace, the filters as chosen, the entry open, and the person's calendar and
/// minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditArgs {
    pub workspace: WorkspaceId,
    pub actor: Option<PersonId>,
    /// One of the contract's actions; `None`: any.
    pub action: Option<&'static str>,
    pub open: Option<AuditEntryId>,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// One field an entry changed: "Name: Mods → Moderators".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeLine {
    pub field: String,
    pub before: String,
    pub after: String,
    /// "Name changed from Mods to Moderators".
    pub a11y_label: String,
}

/// An entry's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRow {
    pub id: AuditEntryId,
    /// "Elena Petrova"; "Kizuna" for the system.
    pub actor: String,
    /// "Updated role".
    pub action: String,
    /// "Moderator"; empty: none.
    pub target: String,
    /// "Today 10:58".
    pub when: String,
    /// "Elena Petrova Updated role: Moderator, Today 10:58".
    pub a11y_label: String,
    pub open: bool,
    pub changes: Vec<ChangeLine>,
    /// "Reason: spam links"; empty: none.
    pub reason: String,
}

/// A filter's choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterChoice<T> {
    pub value: Option<T>,
    pub label: String,
}

/// The audit log page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditModel {
    pub workspace: WorkspaceId,
    pub state: Loading,
    pub error: Option<String>,
    /// "128 entries", "10,000+ entries".
    pub count: String,
    pub rows: Vec<AuditRow>,
    pub more: bool,
    pub fetching: bool,
    pub actors: Vec<FilterChoice<PersonId>>,
    pub actor: usize,
    pub actions: Vec<FilterChoice<&'static str>>,
    pub action: usize,
    pub may: May,
}

/// An action's words ("Updated role"); one this build doesn't know, as sent.
#[must_use]
pub fn action_words(action: &str) -> String {
    w::ACTION_WORDS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or_else(|| action.to_owned(), |(_, words)| (*words).to_owned())
}

/// A field's words: "default_channel" → "Default channel".
#[must_use]
pub fn field_words(field: &str) -> String {
    let spaced = field.replace('_', " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The filters the log was asked for match these args.
fn shows(engine: &Engine, args: &AuditArgs) -> bool {
    engine.audit_log().query().is_some_and(|q| match &q.scope {
        AuditScope::Workspace(f) => f.workspace == args.workspace,
        AuditScope::Mine { .. } => false,
    })
}

impl ViewModel for AuditModel {
    type Args = AuditArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Workspaces,
            Topic::AuditLog,
            Topic::Access(args.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let log = engine.audit_log();
        let ours = shows(engine, args);
        let entries: &[AuditEntry] = if ours { log.entries() } else { &[] };
        let error = ours.then(|| log.error().map(str::to_owned)).flatten();
        let state = match (ours && log.loaded(), &error) {
            (true, _) => Loading::Ready,
            (false, Some(_)) => Loading::Failed,
            (false, None) => Loading::Loading,
        };
        let today = args.calendar.day(args.now_ms);
        let rows = entries
            .iter()
            .filter(|e| e.is_workspace_entry())
            .map(|e| row(engine, e, args, today))
            .collect();
        let mut actors = vec![FilterChoice {
            value: None,
            label: w::ANYONE.to_owned(),
        }];
        for person in entries.iter().filter_map(|e| e.actor) {
            if !actors.iter().any(|a| a.value == Some(person)) {
                actors.push(FilterChoice {
                    value: Some(person),
                    label: name_of(engine, person),
                });
            }
        }
        if let Some(person) = args.actor
            && !actors.iter().any(|a| a.value == Some(person))
        {
            actors.push(FilterChoice {
                value: Some(person),
                label: name_of(engine, person),
            });
        }
        let actor = actors
            .iter()
            .position(|a| a.value == args.actor)
            .unwrap_or(0);
        let mut actions = vec![FilterChoice {
            value: None,
            label: w::ANY_ACTION.to_owned(),
        }];
        actions.extend(WORKSPACE_ACTIONS.iter().map(|(a, _)| FilterChoice {
            value: Some(*a),
            label: action_words(a),
        }));
        let action = actions
            .iter()
            .position(|a| a.value == args.action)
            .unwrap_or(0);
        let total = if ours { log.total() } else { 0 };
        let count = if ours && log.total_capped() {
            format!("{}+ {}", w::number(total.into()), w::ENTRIES)
        } else if total == 1 {
            format!("1 {}", w::ENTRY)
        } else {
            format!("{} {}", w::number(total.into()), w::ENTRIES)
        };
        Self {
            workspace: ws,
            state,
            error,
            count,
            rows,
            more: ours && log.more(),
            fetching: ours && log.fetching(),
            actors,
            actor,
            actions,
            action,
            may: if owns(engine, ws) {
                May::yes()
            } else {
                May::of(engine, ws, VIEW_AUDIT_LOG)
            },
        }
    }
}

/// Entry `e`'s row.
fn row(engine: &Engine, e: &AuditEntry, args: &AuditArgs, today: i64) -> AuditRow {
    let actor = e
        .actor
        .map_or_else(|| w::SYSTEM.to_owned(), |p| name_of(engine, p));
    let action = action_words(&e.action);
    let when = args.calendar.time(e.occurred_at_ms, today).label;
    let target = e.target_label.clone();
    let a11y_label = if target.is_empty() {
        format!("{actor} {action}, {when}")
    } else {
        format!("{actor} {action}: {target}, {when}")
    };
    let changes = e
        .changes
        .iter()
        .map(|c| {
            let field = field_words(&c.field);
            let blank = |s: &str| {
                if s.is_empty() {
                    w::NOTHING.to_owned()
                } else {
                    s.to_owned()
                }
            };
            let (before, after) = (blank(&c.before), blank(&c.after));
            ChangeLine {
                a11y_label: format!("{field} {} {before} {} {after}", w::CHANGED_FROM, w::TO),
                field,
                before,
                after,
            }
        })
        .collect();
    AuditRow {
        id: e.id,
        actor,
        action,
        target,
        when,
        a11y_label,
        open: args.open == Some(e.id),
        changes,
        reason: if e.reason.is_empty() {
            String::new()
        } else {
            format!("{} {}", w::REASON, e.reason)
        },
    }
}
