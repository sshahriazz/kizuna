//! Scheduled messages (slice 7.5): the person's messages waiting to be
//! sent, soonest first (`messaging.fetch_scheduled`), fetched once asked
//! for and again on every signed-in connection not resumed.
//!
//! - Scheduling, moving or cancelling one (yours answered, or
//!   `messaging.scheduled_updated` from another device or the server's
//!   job) changes the list at once: one sent or cancelled leaves it; one
//!   that couldn't be sent stays, failed, with why, until the list is
//!   fetched again.
//! - Signing out or in forgets it.

use kizuna_client_core::backend::{
    BackendError, CommandId, MessagingReply, Push, Reply, ScheduledMessage, ScheduledStatus,
};

/// The scheduled messages store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scheduled {
    /// Soonest first.
    list: Vec<ScheduledMessage>,
    loaded: bool,
    fetching: Option<CommandId>,
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
}

impl Scheduled {
    /// The messages waiting (and those that couldn't be sent), soonest
    /// first.
    #[must_use]
    pub fn list(&self) -> &[ScheduledMessage] {
        &self.list
    }

    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Fetch `id` went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId) -> bool {
        self.wanted = true;
        self.fetching.replace(id).is_none()
    }

    /// Forgets it (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        if self.fetching == Some(id) {
            self.fetching = None;
            match result {
                Ok(Reply::Messaging(MessagingReply::ScheduledList(list))) => {
                    self.list.clone_from(list);
                    self.sort();
                    self.loaded = true;
                    self.error = None;
                }
                Ok(_) => self.error = Some(BackendError::NotUnderstood.message().to_owned()),
                Err(e) => self.error = Some(e.message().to_owned()),
            }
        } else if let Ok(Reply::Messaging(MessagingReply::Scheduled(now))) = result {
            self.updated(now);
        }
        *self != before
    }

    /// Something the server pushed; true if it changed the list.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::ScheduledUpdated(now) = push else {
            return false;
        };
        let before = self.clone();
        self.updated(now);
        *self != before
    }

    fn updated(&mut self, now: &ScheduledMessage) {
        self.list.retain(|s| s.id != now.id);
        if matches!(
            now.status,
            ScheduledStatus::Scheduled | ScheduledStatus::Failed
        ) {
            self.list.push(now.clone());
            self.sort();
        }
    }

    fn sort(&mut self) {
        self.list.sort_by_key(|s| (s.send_at_ms, s.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_id as id;

    fn scheduled(name: &str, send_at_ms: i64, status: ScheduledStatus) -> ScheduledMessage {
        ScheduledMessage {
            id: id(name),
            channel: id("general"),
            text: Some(name.into()),
            send_at_ms,
            status,
            message: None,
            failure: String::new(),
            created_at_ms: 1,
        }
    }

    fn names(s: &Scheduled) -> Vec<i64> {
        s.list().iter().map(|m| m.send_at_ms).collect()
    }

    #[test]
    fn the_list_is_soonest_first_and_follows_changes() {
        let mut s = Scheduled::default();
        assert!(s.asked(1));
        let list = vec![
            scheduled("b", 20, ScheduledStatus::Scheduled),
            scheduled("a", 10, ScheduledStatus::Scheduled),
        ];
        let answer = Ok(Reply::Messaging(MessagingReply::ScheduledList(list)));
        assert!(s.replied(1, &answer));
        assert_eq!(names(&s), [10, 20]);
        // Moved (yours), sent (pushed), failed (pushed).
        let moved = Ok(Reply::Messaging(MessagingReply::Scheduled(scheduled(
            "a",
            30,
            ScheduledStatus::Scheduled,
        ))));
        assert!(s.replied(2, &moved));
        assert_eq!(names(&s), [20, 30]);
        let sent = scheduled("b", 20, ScheduledStatus::Sent);
        assert!(s.pushed(&Push::ScheduledUpdated(sent)));
        let failed = scheduled("a", 30, ScheduledStatus::Failed);
        assert!(s.pushed(&Push::ScheduledUpdated(failed)));
        assert_eq!(
            s.list().iter().map(|m| m.status).collect::<Vec<_>>(),
            [ScheduledStatus::Failed]
        );
    }
}
