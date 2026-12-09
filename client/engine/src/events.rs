//! What the backend says, applied: each event marks exactly the topics
//! whose state it changed.

use std::time::Duration;

use kizuna_client_core::backend::{
    BackendError, CommandId, Event, Moment, PersonId, Push, Reply, ServerInfo, SignedOutReason,
    Status, WorkspaceId,
};

use crate::{Effect, Engine, Notice, Topic, UpdateRequired};

impl Engine {
    pub(crate) fn apply(&mut self, event: Event, now: Moment) {
        match event {
            Event::Status(status) => self.status_changed(status),
            Event::Queued(id) => {
                if self.queued.insert(id) {
                    self.topics.mark(Topic::Outbox);
                }
                // A send of yours shows queued (the store says, at settle).
                self.messages.queued(id);
            }
            Event::Reply(id, result) => self.replied(id, result, now),
            Event::Welcome(info) => self.welcomed(info, now),
            Event::UpdateRequired {
                min_client_version,
                release_url,
            } => {
                self.update_required = Some(UpdateRequired {
                    min_client_version,
                    release_url,
                });
                self.topics.mark(Topic::Connection);
            }
            Event::SignedOut(reason) => self.server_signed_out(reason),
            Event::Pushed(push) => self.pushed(push),
        }
    }

    fn status_changed(&mut self, status: Status) {
        let (before, was_down) = (self.status, self.was_down);
        self.status = status;
        match status {
            Status::Offline => {
                self.was_down = true;
                self.announce(
                    "You're offline. Messages you send wait and go out when you're back.",
                    false,
                );
            }
            Status::Reconnecting { attempt: 1, .. } => {
                self.was_down = true;
                self.announce("Lost the connection to the server. Reconnecting…", false);
            }
            Status::Connected { .. } if self.was_down => {
                self.was_down = false;
                let text = match self.queued.len() {
                    0 => "Connected again.".to_owned(),
                    1 => "Connected again. Sending 1 waiting message.".to_owned(),
                    n => format!("Connected again. Sending {n} waiting messages."),
                };
                self.announce(text, false);
            }
            Status::Connecting | Status::Connected { .. } | Status::Reconnecting { .. } => {}
        }
        if status != before || self.was_down != was_down {
            self.topics.mark(Topic::Connection);
        }
        // The outbox goes out on connecting: those commands are in flight.
        if status.is_connected() && !before.is_connected() {
            if !self.queued.is_empty() {
                self.queued.clear();
                self.topics.mark(Topic::Outbox);
            }
            self.messages.connected();
        }
    }

    fn replied(&mut self, id: CommandId, result: Result<Reply, BackendError>, now: Moment) {
        let was_pending = self.pending.remove(&id);
        if self.queued.remove(&id) || was_pending {
            self.topics.mark(Topic::Outbox);
        }
        if let Err(e @ BackendError::Api(api)) = &result
            && e.is_rate_limited()
        {
            // No wait named: the next command may go at once.
            self.slowed(api.retry_after.unwrap_or(Duration::from_millis(1)), now);
        }
        if self.workspaces.replied(id, &result) {
            self.topics.mark(Topic::Workspaces);
        }
        if let Some(workspace) = self.channels.replied(id, &result) {
            self.topics.mark(Topic::Channels(workspace));
        }
        let (subscribed, refused) = (
            self.messages.subscribed().to_vec(),
            self.messages.refused().to_vec(),
        );
        // Pages and sends: the store says what changed, at settle.
        self.messages.replied(id, &result);
        if subscribed != self.messages.subscribed() || refused != self.messages.refused() {
            self.topics.mark(Topic::Subscriptions);
        }
        if self.people.replied(id, &result) {
            self.topics.mark(Topic::People);
        }
        self.notices.push(Notice::Replied(id, result));
    }

    /// A connection opened. Every signed-in one starts from the server's
    /// lists, and is live again for what was open.
    fn welcomed(&mut self, info: ServerInfo, now: Moment) {
        let signed_in = info.principal_id.is_some();
        self.server = Some(info);
        // It took this build.
        self.update_required = None;
        self.topics.mark(Topic::Connection);
        if !signed_in {
            return;
        }
        self.fetch_workspaces(now);
        let asked: Vec<WorkspaceId> = self.channels.workspaces().collect();
        for workspace in asked {
            self.ask_channels(workspace, now);
        }
        // Catching up on what came meanwhile (the pages go at settle), and
        // those whose names weren't known are asked for again.
        self.subscribe(now);
        self.messages.reconnected();
        self.people.forget_unknown();
        let authors: Vec<PersonId> = self
            .messages
            .wanted()
            .into_iter()
            .flat_map(|c| self.messages.get(c))
            .map(|m| m.author_id)
            .collect();
        for author in authors {
            self.people.want(author);
        }
    }

    /// The server no longer takes the session (the connection already went
    /// on signed out): forget it, and what this device kept of the person.
    fn server_signed_out(&mut self, reason: SignedOutReason) {
        // Signed out here already (the old connection heard it late), or
        // the simulation.
        if !self.live || self.account.is_none() {
            return;
        }
        self.account = None;
        self.signed_out = Some(reason);
        self.topics.mark(Topic::Account);
        self.sync_me();
        self.forget_workspaces();
        self.effects.push(Effect::ForgetSession);
        self.effects.push(Effect::ForgetAccountState);
    }

    fn pushed(&mut self, push: Push) {
        if self.workspaces.pushed(&push) {
            self.topics.mark(Topic::Workspaces);
        }
        if let Some(workspace) = self.channels.pushed(&push) {
            self.topics.mark(Topic::Channels(workspace));
        }
        // Messages and heads: the store says, at settle.
        self.messages.pushed(&push);
        if matches!(push, Push::SessionOpened(_) | Push::SessionRevoked { .. }) {
            self.notices.push(Notice::Pushed(push));
        }
    }

    /// A command was refused for going too fast: say so once, and wait
    /// `retry_after` from `now` before saying commands may go again.
    fn slowed(&mut self, retry_after: Duration, now: Moment) {
        let already = self.slow_down(now).is_some();
        let until = now + retry_after;
        let until = self.slow_until.map_or(until, |u| u.max(until));
        if self.slow_until != Some(until) {
            self.slow_until = Some(until);
            self.topics.mark(Topic::SlowDown);
        }
        if !already {
            let secs = seconds(retry_after);
            let unit = if secs == 1 { "second" } else { "seconds" };
            self.announce(
                format!("Slow down. You can send again in {secs} {unit}."),
                true,
            );
        }
    }

    /// "Slow down" is over once `now` reaches its end.
    pub(crate) fn slow_down_ends(&mut self, now: Moment) {
        if self.slow_until.is_some_and(|until| until <= now) {
            self.slow_until = None;
            self.topics.mark(Topic::SlowDown);
        }
    }
}

/// Whole seconds in `left`, rounded up (what a countdown shows).
fn seconds(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}
