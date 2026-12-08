//! The live workspace log (follow-up 10.5; docs/02 §9.39): a workspace's
//! new audit entries go to the connections here with its log open, as
//! `audit.event_recorded`.
//!
//! - **Who has it open:** the connection's last `audit.fetch_audit_events`
//!   that named a workspace and was allowed (the gateway notes it; reading
//!   one's own activity closes it). Re-checked at delivery: each person's
//!   `view_audit_log` there is asked again (decision cache), so someone
//!   who lost it hears nothing more.
//! - **What is new:** every second this node reads the audit chains'
//!   heads; the entries written since the last read, in the watched
//!   workspaces, are read in one query. A chain is written one entry at a
//!   time under its head's lock, so everything up to a head is committed
//!   and nothing appears below it later: nothing is missed or sent twice,
//!   whichever node wrote it. With nobody watching, only the heads are
//!   read (16 rows).
//! - **Read first, push last:** the entries and the permission answers
//!   are all read before the first push.

use std::collections::HashMap;
use std::time::Duration;

use kizuna_contract_audit as contract;
use kizuna_kernel::{LongLived, Pace};
use prost::Message as _;
use uuid::Uuid;

use crate::gateway::registry::{Push, Sessions};
use crate::workspaces::{Error, Workspaces};

/// How often the heads are read.
const EVERY: Duration = Duration::from_secs(1);
/// After a failure.
const AFTER_FAILING: Duration = Duration::from_secs(5);

/// The loop that tells open logs of their new entries.
pub struct LiveLog {
    workspaces: Workspaces,
    sessions: Sessions,
    /// The heads at the last read (`None` before the first).
    marks: Option<Vec<(i16, i64)>>,
}

impl LiveLog {
    #[must_use]
    pub fn new(workspaces: Workspaces, sessions: Sessions) -> Self {
        Self {
            workspaces,
            sessions,
            marks: None,
        }
    }

    /// One read: how many pushes it made.
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the marks stay, so the next
    /// read catches up).
    pub async fn run_once(&mut self) -> Result<usize, Error> {
        let heads = self.workspaces.audit_heads().await?;
        let Some(after) = self.marks.replace(heads.clone()) else {
            return Ok(0);
        };
        let watchers = self.sessions.audit_log_watchers();
        if watchers.is_empty() || after == heads {
            return Ok(0);
        }
        let mut watched: Vec<Uuid> = watchers.iter().map(|(_, _, ws)| *ws).collect();
        watched.sort_unstable();
        watched.dedup();
        let entries = match self
            .workspaces
            .new_audit_entries(&watched, &after, &heads)
            .await
        {
            Ok(entries) => entries,
            Err(e) => {
                self.marks = Some(after);
                return Err(e);
            }
        };
        if entries.is_empty() {
            return Ok(0);
        }
        // Who may still see each log, asked once per person and workspace.
        let mut may: HashMap<(Uuid, Uuid), bool> = HashMap::new();
        for (_, person, ws) in &watchers {
            if !may.contains_key(&(*person, *ws)) && entries.iter().any(|(w, _)| w == ws) {
                let allowed = self.workspaces.may_view_audit_log(*person, *ws).await;
                may.insert((*person, *ws), allowed);
            }
        }
        // Push last: nothing is awaited from here on.
        let mut pushed = 0;
        for (ws, event) in entries {
            let to: Vec<Uuid> = watchers
                .iter()
                .filter(|(_, person, w)| *w == ws && may.get(&(*person, ws)) == Some(&true))
                .map(|(connection, _, _)| *connection)
                .collect();
            if to.is_empty() {
                continue;
            }
            let push = Push::new(
                contract::EVENT_RECORDED,
                contract::EventRecorded { event: Some(event) }.encode_to_vec(),
            );
            self.sessions.push_to_connections(&to, &push);
            pushed += to.len();
        }
        Ok(pushed)
    }
}

impl LongLived for LiveLog {
    async fn step(&mut self) -> Pace {
        match self.run_once().await {
            Ok(_) => Pace::After(EVERY),
            Err(e) => {
                tracing::warn!(error = %e, "the live audit log wasn't read; trying again");
                Pace::After(AFTER_FAILING)
            }
        }
    }
}
