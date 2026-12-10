//! What operators see and do (`kizuna ops sessions`, `close-session`,
//! chaos tooling), and the identity module's [`SessionListener`]: a
//! sign-in opened or ended. Split from [`super`] to keep it small.

use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_module_identity::{Ended, SessionEnd, SessionListener};
use uuid::Uuid;

use super::{Ending, Push, SessionInfo, Sessions, reason_of};

impl Sessions {
    /// Every connected session, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<SessionInfo> {
        let table = self.table();
        let mut out: Vec<SessionInfo> = table
            .sessions
            .iter()
            .filter(|(_, e)| e.detached.is_none())
            .map(|(id, e)| e.info(*id))
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id)); // UUIDv7: by opening time
        out
    }

    /// Asks session `id` to close (the client reconnects and resumes);
    /// false if there is no such connected session or it is already
    /// closing.
    pub fn close(&self, id: Uuid) -> bool {
        self.end(id, Ending::Close)
    }

    /// Drops session `id`'s connection without closing it (chaos tooling):
    /// the app sees the connection vanish, as if it had broken.
    pub fn kill(&self, id: Uuid) -> bool {
        self.end(id, Ending::Drop)
    }

    fn end(&self, id: Uuid, how: Ending) -> bool {
        let close = self
            .table()
            .sessions
            .get_mut(&id)
            .and_then(|e| e.wires.close.take());
        close.is_some_and(|c| c.send(how).is_ok())
    }
}

impl SessionListener for Sessions {
    fn opened(&self, principal: Uuid, session: &sessions::Session, _new_device: bool) {
        let push = Push::new(
            sessions::SESSION_OPENED,
            sessions::SessionOpened {
                session: Some(session.clone()),
            }
            .encode_to_vec(),
        );
        let new = Uuid::from_slice(&session.id).ok();
        for entry in self.table().sessions.values_mut() {
            if entry
                .caller
                .is_some_and(|c| c.principal == principal && Some(c.session) != new)
            {
                entry.push(&push);
            }
        }
    }

    fn ended(&self, ended: &[Ended], why: SessionEnd) {
        let reason = reason_of(why);
        let mut table = self.table();
        let mut gone = Vec::new();
        for end in ended {
            let push = Push::new(
                sessions::SESSION_REVOKED,
                sessions::SessionRevoked {
                    session_id: end.session_id.as_bytes().to_vec(),
                }
                .encode_to_vec(),
            );
            for (id, entry) in &mut table.sessions {
                let Some(caller) = entry.caller else { continue };
                if caller.session == end.session_id {
                    // A detached one can't be resumed any more.
                    if entry.detached.is_some() {
                        gone.push(*id);
                    } else if let Some(tell) = entry.wires.signed_out.take() {
                        let _ = tell.send(reason);
                    }
                } else if caller.principal == end.principal_id {
                    entry.push(&push);
                }
            }
        }
        for id in gone {
            table.remove(id);
        }
    }
}
