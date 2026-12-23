//! What the backend says, applied: each event marks exactly the topics
//! whose state it changed.

use std::time::Duration;

use kizuna_client_core::backend::{
    BackendError, ChannelDeltas, ChatMessage, CommandId, Event, MessagingReply, Moment, PersonId,
    Push, Reply, ServerInfo, SessionStart, Status, WorkspaceId,
};

use crate::retrying::Class;
use crate::{Engine, Notice, Topic, UpdateRequired, requests};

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
                let required = UpdateRequired {
                    min_client_version,
                    release_url,
                };
                self.update_required = Some(required.clone());
                self.topics.mark(Topic::Connection);
                self.notices.push(Notice::UpdateRequired(required));
            }
            Event::SignedOut(reason) => self.server_signed_out(reason),
            Event::Pushed(push) => self.pushed(push, now),
            Event::Resync => self.resynced(now),
            Event::Heads(heads) => self.heads(&heads, now),
            Event::Replayed => {
                self.release_held_alerts();
                self.tags_known_again();
            }
        }
    }

    fn status_changed(&mut self, status: Status) {
        if !status.is_connected() {
            // A replay cut short never ends: its alerts go now.
            self.release_held_alerts();
        }
        let (before, was_down) = (self.status, self.was_down);
        self.status = status;
        match status {
            Status::Offline => {
                self.was_down = true;
                self.announce_connection(
                    "You're offline. Messages you send wait and go out when you're back.",
                    false,
                );
            }
            Status::Failed => {
                self.was_down = true;
                self.announce_connection(
                    "Can't connect to the server. Messages you send wait and go out once it's back. Choose Retry to try again.",
                    false,
                );
            }
            Status::Reconnecting { attempt: 1, .. } => {
                self.was_down = true;
                self.announce_connection("Lost the connection to the server. Reconnecting…", false);
            }
            Status::Connected { .. } if self.was_down => {
                self.was_down = false;
                // Your messages only: a fetch waiting isn't one.
                let messages = self
                    .queued
                    .iter()
                    .filter(|id| self.retrying.is_send(**id))
                    .count()
                    + self.retrying.sends_waiting();
                let text = match messages {
                    0 => "Connected again.".to_owned(),
                    1 => "Connected again. Sending 1 waiting message.".to_owned(),
                    n => format!("Connected again. Sending {n} waiting messages."),
                };
                self.announce_connection(text, false);
            }
            // Asleep is quiet: nobody is there, and waking reconnects.
            Status::Connecting
            | Status::Connected { .. }
            | Status::Reconnecting { .. }
            | Status::Suspended => {}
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
        // A send that landed by its own message was settled then (O7); its
        // late answer still starts the channel's slow mode (the server
        // took it, so the countdown runs from then).
        if let Some(channel) = self.retrying.answer_of_landed(id) {
            self.messages.slow_mode_in(channel, &result, now);
            return;
        }
        // "Slow down" is your sends': the server limits them apart, and a
        // refused fetch (mostly in the background, after a reconnect)
        // waits quietly in its own queue. Said once per episode: not
        // again while one runs (a send of its queue refused again only
        // moves the countdown).
        let send = self.retrying.is_send(id);
        let episode = self.slow_down(now).is_some() || self.retrying.lane_busy(Class::Sends);
        self.retrying.lane_answered(id);
        // A channel's slow mode isn't going too fast: that channel's sends
        // wait for its countdown (the store's, below), the rest go.
        if let Err(e @ BackendError::Api(api)) = &result
            && e.is_rate_limited()
            && !e.is_slowed()
            && send
        {
            // No wait named: the next command may go at once.
            self.slowed(
                api.retry_after.unwrap_or(Duration::from_millis(1)),
                now,
                !episode,
            );
        }
        // Slow mode (C22): the channel's countdown, from a send's answer
        // or its refusal, before the policy holds it or the store lets it
        // go.
        self.messages.slow_mode(id, &result, now);
        // A failure the policy retries: still unanswered, it goes again
        // when due (`releasing`); only the last answer comes here.
        if self.held(id, &result, now) {
            return;
        }
        self.answered(id, result, now);
    }

    /// Command `id`'s answer, `result`, for the stores and views (once).
    pub(crate) fn answered(
        &mut self,
        id: CommandId,
        result: Result<Reply, BackendError>,
        now: Moment,
    ) {
        // A fetch that failed is repaired by the next welcome (`resume`).
        self.note_failed_fetch(id, &result);
        // The changes it carried, whose own failure came: answered so too.
        let carried = self.retrying.answered(id, &result);
        let was_pending = self.pending.remove(&id);
        if self.queued.remove(&id) || was_pending {
            self.topics.mark(Topic::Outbox);
        }
        if self.workspaces.replied(id, &result) {
            self.topics.mark(Topic::Workspaces);
        }
        // Left: its channels go too; a move of the rail refused: the
        // server's order comes back.
        self.forget_gone(now);
        if self.workspaces.take_stale() {
            self.fetch_workspaces(now);
        }
        if let Some(workspace) = self.channels.replied(id, &result) {
            self.topics.mark(Topic::Channels(workspace));
        }
        // Pages and sends: the store says what changed, at settle (the
        // messages of yours it took land their sends, O7).
        if self.messages.replied(id, &result) {
            self.topics.mark(Topic::Subscriptions);
        }
        // Channels the server won't send any more: their windows go.
        if let Ok(Reply::Messaging(
            MessagingReply::Subscribed { refused, .. }
            | MessagingReply::Deltas(ChannelDeltas { refused, .. }),
        )) = &result
        {
            self.forget_channels(refused, now);
        }
        self.own_answered(&result);
        if self.people.replied(id, &result) {
            self.topics.mark(Topic::People);
        }
        let sessions = self.sessions.replied(id, &result);
        if sessions.changed {
            self.topics.mark(Topic::Sessions);
        }
        if sessions.fetch_again {
            // What is still signed in comes back.
            self.fetch_sessions(now);
        }
        if self.settings.replied(id, &result) {
            self.topics.mark(Topic::Preferences);
        }
        if self.layout.replied(id, &result) {
            self.topics.mark(Topic::Layout);
        }
        if self.presences.replied(id, &result) {
            self.topics.mark(Topic::Presence);
        }
        if self.invitations.replied(id, &result) {
            self.topics.mark(Topic::Invitations);
        }
        self.conversation_answered(id, &result, now);
        self.messaging_answered(id, &result, now);
        self.readstate_answered(id, &result, now);
        self.media_answered(id, &result, now);
        self.access_answered(id, &result, now);
        self.compliance_answered(id, &result);
        self.notices.push(Notice::Replied(id, result.clone()));
        for older in carried {
            self.answered(older, result.clone(), now);
        }
    }

    /// A connection opened. Every signed-in one catches up: from the
    /// server's lists, live again for what was open; or, resumed, from
    /// what the server replays (`resume`).
    fn welcomed(&mut self, info: ServerInfo, now: Moment) {
        // The last connection's replay, if it never ended, is over.
        self.release_held_alerts();
        let (signed_in, start) = (info.principal_id.is_some(), info.start);
        // The server holds no presence for the person (a day with nothing
        // of theirs open, or it restarted): their choice goes again, so the
        // picker never shows one the server dropped. Held, what they last
        // chose on any device stands (a phone's online over this device's
        // old do not disturb, G65).
        let forgotten = signed_in && start != SessionStart::Resumed && !info.presence_kept;
        self.server = Some(info.clone());
        // It took this build.
        self.update_required = None;
        self.topics.mark(Topic::Connection);
        self.notices.push(Notice::Welcomed(info));
        if signed_in {
            self.catch_up_after(start, now);
        }
        if let Some(choice) = self.presences.choice().filter(|_| forgotten) {
            let id = self.send(requests::set_presence(choice), now);
            self.presences.asked_set(id);
        }
    }

    /// From the server's state again, on a signed-in connection (each new
    /// one not resumed, and a resync): the lists this device holds are
    /// asked for again, it is live again for what is open, and its
    /// channels catch up.
    pub(crate) fn catch_up(&mut self, now: Moment) {
        self.fetch_workspaces(now);
        self.fetch_preferences(now);
        if self.sessions.wanted() {
            self.fetch_sessions(now);
        }
        if self.invitations.wanted() {
            self.fetch_my_invites(now);
        }
        self.conversation_welcomed(now);
        self.messaging_welcomed(now);
        self.readstate_welcomed(now);
        self.media_welcomed(now);
        self.access_welcomed(now);
        self.compliance_welcomed(now);
        // The server forgot whose presence this device watches: the set
        // goes again (at settle). The person's own choice goes again only
        // if the welcome says the server forgot it too (`welcomed`).
        self.presences.reconnected();
        let asked: Vec<WorkspaceId> = self.channels.workspaces().collect();
        for workspace in asked {
            self.ask_channels(workspace, now);
        }
        // Catching up on what came meanwhile: live again first, then one
        // resync from where each channel is (new messages, and edits,
        // deletes and threads too; a gap too big for deltas, or a resync
        // that failed, catches up by pages), and the newest page for
        // windows without one (pages go at settle). Those whose names
        // weren't known are asked for again.
        self.subscribe(now);
        self.messages.reconnected();
        self.resync(now);
        self.people.forget_unknown();
        // Your own profile, once a signed-in connection: your sign-in says only your names, so
        // your picture and the colour you chose come with it (G39: your avatar everywhere).
        if let Some(me) = self.people.me().map(|p| p.id) {
            self.people.refresh(me);
        }
        self.thread_lookups.forget_unknown();
        let authors: Vec<PersonId> = self
            .messages
            .wanted()
            .into_iter()
            .flat_map(|c| self.messages.get(c))
            .flat_map(ChatMessage::people)
            .collect();
        for author in authors {
            self.people.want(author);
        }
    }

    fn pushed(&mut self, push: Push, now: Moment) {
        if self.workspaces.pushed(&push) {
            self.topics.mark(Topic::Workspaces);
        }
        // Left elsewhere, or removed: its channels go too.
        self.forget_gone(now);
        if let Some(workspace) = self.channels.pushed(&push) {
            self.topics.mark(Topic::Channels(workspace));
        }
        if self.sessions.pushed(&push) {
            self.topics.mark(Topic::Sessions);
        }
        if self.settings.pushed(&push) {
            self.topics.mark(Topic::Preferences);
        }
        if self.people.pushed(&push) {
            self.topics.mark(Topic::People);
        }
        if self.layout.pushed(&push) {
            self.topics.mark(Topic::Layout);
        }
        if self.presences.pushed(&push) {
            self.topics.mark(Topic::Presence);
        }
        if self.invitations.pushed(&push) {
            self.topics.mark(Topic::Invitations);
        }
        self.conversation_pushed(&push, now);
        self.messaging_pushed(&push, now);
        self.readstate_pushed(&push);
        self.media_pushed(&push);
        self.access_pushed(&push, now);
        self.compliance_pushed(&push);
        // Messages and heads: the store says, at settle (your reactions
        // are marked yours; your own message, if it took it, lands its
        // send, O7).
        self.messages.set_me(self.me_id());
        self.messages.pushed(&push);
        self.own_pushed(&push);
    }

    /// A send was refused for going too fast: wait `retry_after` from
    /// `now` before saying sends may go again, and say so if `announce`
    /// (a new episode).
    fn slowed(&mut self, retry_after: Duration, now: Moment, announce: bool) {
        let until = now + retry_after;
        let until = self.slow_until.map_or(until, |u| u.max(until));
        if self.slow_until != Some(until) {
            self.slow_until = Some(until);
            self.topics.mark(Topic::SlowDown);
        }
        if announce {
            let secs = crate::seconds(retry_after);
            let unit = if secs == 1 { "second" } else { "seconds" };
            self.announce_connection(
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
