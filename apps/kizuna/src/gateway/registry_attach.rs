//! Registering a connection, resuming a detached session on a new one,
//! and letting go (detached for a resume, or removed). Split from
//! [`super`] to keep it small.

use std::net::IpAddr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use super::{
    Caller, Ending, Entry, RESUME_TOKEN_LEN, Registered, Replay, Sessions, Signals, new_token,
    wires,
};

impl Registered {
    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// The token that resumes this session (empty: it can't be resumed,
    /// signed out or no randomness).
    #[must_use]
    pub fn resume_token(&self) -> Vec<u8> {
        self.token.map(|t| t.to_vec()).unwrap_or_default()
    }

    /// The connection went but the session may come back: kept (still
    /// hearing and buffering) for `REPLAY_AGE`. A session that can't be
    /// resumed (no token) is removed.
    pub fn detach(mut self) {
        self.done = true;
        let mut table = self.sessions.table();
        let Some(entry) = table.sessions.get_mut(&self.id) else {
            return;
        };
        if entry.generation != self.generation {
            return;
        }
        if entry.token.is_none() {
            table.remove(self.id);
            return;
        }
        entry.detached = Some(Instant::now());
        entry.wires.close = None;
        entry.wires.signed_out = None;
        let ip = entry.ip;
        table.disconnect(ip);
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let mut table = self.sessions.table();
        if table
            .sessions
            .get(&self.id)
            .is_some_and(|e| e.generation == self.generation)
        {
            table.remove(self.id);
        }
    }
}

impl Sessions {
    /// Adds a session, signed in as `caller` (or not).
    pub fn register(
        &self,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
        caller: Option<Caller>,
    ) -> (Registered, Signals) {
        let id = Uuid::now_v7();
        let (wires, signals) = wires(Vec::new());
        let token = caller.and_then(|_| new_token());
        let opened_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let mut table = self.table();
        let now = Instant::now();
        table.sweep(now);
        table.sessions.insert(
            id,
            Entry {
                ip,
                client_version: client_version.to_owned(),
                platform: platform.to_owned(),
                caller,
                opened_unix_ms,
                opened: now,
                wires,
                channels: Vec::new(),
                audit_log: None,
                replay: Replay::default(),
                token,
                generation: 0,
                detached: None,
                behind: false,
            },
        );
        if let Some(token) = token {
            table.tokens.insert(token, id);
        }
        table.connect(ip);
        drop(table);
        (
            Registered {
                sessions: self.clone(),
                id,
                generation: 0,
                token,
                done: false,
            },
            signals,
        )
    }

    /// Resumes the session `token` was given for, on a new connection, if
    /// it is `caller`'s and its buffer still holds everything after `seen`
    /// (the last `session_seq` the app got): its id, and its missed events
    /// in the signals. `None` otherwise (the app resyncs); a session that
    /// can't be resumed any more is let go.
    pub fn resume(
        &self,
        token: &[u8],
        seen: u64,
        caller: Caller,
        ip: IpAddr,
        client_version: &str,
        platform: &str,
    ) -> Option<(Registered, Signals)> {
        let token: [u8; RESUME_TOKEN_LEN] = token.try_into().ok()?;
        let now = Instant::now();
        let mut table = self.table();
        table.sweep(now);
        let id = *table.tokens.get(&token)?;
        let entry = table.sessions.get(&id)?;
        if entry.caller != Some(caller) {
            return None;
        }
        let Some(missed) = entry.replay.after(seen, now) else {
            table.remove(id);
            return None;
        };
        let fresh = new_token();
        let (wires, signals) = wires(missed);
        let entry = table.sessions.get_mut(&id)?;
        let old_ip = entry.ip;
        let was_connected = entry.detached.is_none();
        // Still connected (the app saw it die first): that one goes.
        if let Some(close) = entry.wires.close.take() {
            let _ = close.send(Ending::Replaced);
        }
        entry.wires = wires;
        entry.generation += 1;
        entry.detached = None;
        entry.behind = false;
        entry.ip = ip;
        client_version.clone_into(&mut entry.client_version);
        platform.clone_into(&mut entry.platform);
        entry.token = fresh;
        let generation = entry.generation;
        table.tokens.remove(&token);
        if let Some(fresh) = fresh {
            table.tokens.insert(fresh, id);
        }
        if was_connected {
            table.disconnect(old_ip);
        }
        table.connect(ip);
        drop(table);
        Some((
            Registered {
                sessions: self.clone(),
                id,
                generation,
                token: fresh,
                done: false,
            },
            signals,
        ))
    }

    /// Session `connection` sent what was queued after falling behind: it
    /// hears live again (and tells its app to resync).
    pub fn caught_up(&self, connection: Uuid) {
        if let Some(entry) = self.table().sessions.get_mut(&connection) {
            entry.behind = false;
        }
    }
}
