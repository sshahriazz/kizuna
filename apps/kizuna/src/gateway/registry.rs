//! The node's open sessions: how many (admission), how many per IP address,
//! and a handle to close each one (operators: `kizuna ops sessions`,
//! `kizuna ops close-session`).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use uuid::Uuid;

use super::metrics;

/// What operators see of one session (never its token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub ip: String,
    pub client_version: String,
    pub platform: String,
    /// The person signed in on it; none for a signed-out app (ping only).
    #[serde(default)]
    pub principal: Option<String>,
    /// Unix time in milliseconds when it opened.
    pub opened_unix_ms: u64,
    pub age_ms: u64,
}

struct Entry {
    ip: IpAddr,
    client_version: String,
    platform: String,
    principal: Option<Uuid>,
    opened_unix_ms: u64,
    opened: Instant,
    close: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
struct Table {
    sessions: HashMap<Uuid, Entry>,
    per_ip: HashMap<IpAddr, usize>,
}

/// Every open session on this node. Cheap to clone.
#[derive(Clone, Default)]
pub struct Sessions(Arc<Mutex<Table>>);

/// A session's place in [`Sessions`]: dropping it (the session ending, a
/// panic included) removes it.
pub struct Registered {
    sessions: Sessions,
    id: Uuid,
}

impl Registered {
    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        let mut table = self.sessions.table();
        if let Some(entry) = table.sessions.remove(&self.id) {
            if let Some(n) = table.per_ip.get_mut(&entry.ip) {
                *n -= 1;
                if *n == 0 {
                    table.per_ip.remove(&entry.ip);
                }
            }
            metrics::session_ended();
        }
    }
}

impl Sessions {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Open sessions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.table().sessions.len()
    }

    /// Open sessions from `ip`.
    #[must_use]
    pub fn count_from(&self, ip: IpAddr) -> usize {
        self.table().per_ip.get(&ip).copied().unwrap_or(0)
    }

    /// Adds a session; the receiver fires when an operator closes it.
    pub fn register(
        &self,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
        principal: Option<Uuid>,
    ) -> (Registered, oneshot::Receiver<()>) {
        let id = Uuid::now_v7();
        let (close, closed) = oneshot::channel();
        let opened_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let mut table = self.table();
        table.sessions.insert(
            id,
            Entry {
                ip,
                client_version: client_version.to_owned(),
                platform: platform.to_owned(),
                principal,
                opened_unix_ms,
                opened: Instant::now(),
                close: Some(close),
            },
        );
        *table.per_ip.entry(ip).or_default() += 1;
        drop(table);
        metrics::session_started();
        (
            Registered {
                sessions: self.clone(),
                id,
            },
            closed,
        )
    }

    /// Every open session, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        let table = self.table();
        let mut out: Vec<SessionInfo> = table
            .sessions
            .iter()
            .map(|(id, e)| SessionInfo {
                id: id.to_string(),
                ip: e.ip.to_string(),
                client_version: e.client_version.clone(),
                platform: e.platform.clone(),
                principal: e.principal.map(|p| p.to_string()),
                opened_unix_ms: e.opened_unix_ms,
                age_ms: u64::try_from(e.opened.elapsed().as_millis()).unwrap_or(u64::MAX),
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id)); // UUIDv7: by opening time
        out
    }

    /// Asks session `id` to close (the client reconnects); false if there
    /// is no such session or it is already closing.
    pub fn close(&self, id: Uuid) -> bool {
        let close = self
            .table()
            .sessions
            .get_mut(&id)
            .and_then(|e| e.close.take());
        close.is_some_and(|c| c.send(()).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_counted_per_ip_and_removed_when_dropped() {
        let sessions = Sessions::default();
        let a: IpAddr = "203.0.113.1".parse().unwrap();
        let b: IpAddr = "203.0.113.2".parse().unwrap();
        let (one, _rx1) = sessions.register(a, "0.1.0", "macos", None);
        let (two, _rx2) = sessions.register(a, "0.1.0", "linux", None);
        let (three, _rx3) = sessions.register(b, "0.1.0", "windows", None);
        assert_eq!(
            (
                sessions.len(),
                sessions.count_from(a),
                sessions.count_from(b)
            ),
            (3, 2, 1)
        );
        let list = sessions.list();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, one.id().to_string(), "oldest first");
        drop(two);
        drop(three);
        assert_eq!(
            (
                sessions.len(),
                sessions.count_from(a),
                sessions.count_from(b)
            ),
            (1, 1, 0)
        );
        drop(one);
        assert_eq!(sessions.len(), 0);
    }

    #[test]
    fn closing_signals_the_session_once() {
        let sessions = Sessions::default();
        let (reg, mut closed) =
            sessions.register("127.0.0.1".parse().unwrap(), "0.1.0", "macos", None);
        assert!(closed.try_recv().is_err());
        assert!(sessions.close(reg.id()));
        assert!(closed.try_recv().is_ok());
        assert!(!sessions.close(reg.id()), "already closing");
        assert!(!sessions.close(Uuid::now_v7()), "no such session");
    }
}
