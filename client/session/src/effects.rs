//! A poll's [`Update`] in GPUI: each changed topic notifies its
//! [`crate::Watch`] and becomes a [`SessionEvent`], notices become events,
//! and the engine's effects run here, with what the host supplies (the
//! server's address, the vault, the state folder).

use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{Context, SharedString};
use kizuna_client_core::backend::ChannelId;
use kizuna_client_engine::{Effect, Notice, Topic, Update};
use kizuna_client_store::MessageKey;

use crate::{Announcement, Session, SessionEvent, log_warn};

impl Session {
    /// Tells views what `update` changed (each topic once: its watch is
    /// notified and its event emitted; then what happened once, in order)
    /// and runs its effects. The session itself is not notified: views
    /// wake by topic.
    pub(crate) fn publish(&mut self, update: Update, cx: &mut Context<Self>) {
        let Update {
            topics,
            effects,
            notices,
            next_wake: _,
        } = update;
        // What arrived live goes with its channel's change.
        let mut arrived: BTreeMap<ChannelId, Vec<MessageKey>> = BTreeMap::new();
        for notice in &notices {
            if let Notice::Arrived { channel, added } = notice {
                arrived.entry(*channel).or_default().extend(added);
            }
        }
        for topic in topics {
            let event = match topic {
                Topic::Connection => {
                    self.revive_reads(cx);
                    SessionEvent::Status(self.engine.status())
                }
                Topic::SlowDown => {
                    self.tick_slow_down(cx);
                    SessionEvent::SlowDown
                }
                Topic::Outbox => SessionEvent::Outbox,
                Topic::Account => {
                    self.people_changed(cx);
                    SessionEvent::Account
                }
                Topic::People => {
                    self.people_changed(cx);
                    SessionEvent::People
                }
                Topic::Workspaces => SessionEvent::Workspaces,
                Topic::Channels(workspace) => SessionEvent::Channels { workspace },
                Topic::Subscriptions => SessionEvent::Subscriptions,
                Topic::Messages(channel) => SessionEvent::Messages {
                    channel,
                    added: arrived.remove(&channel).unwrap_or_default(),
                },
                Topic::Head(channel) => SessionEvent::ChannelHead { channel },
                Topic::Sessions => SessionEvent::Sessions,
                Topic::Preferences => SessionEvent::Preferences,
                Topic::Presence => SessionEvent::Presence,
                Topic::Layout => SessionEvent::Layout,
                Topic::Invitations => SessionEvent::Invitations,
                Topic::Dms => SessionEvent::Dms,
                Topic::Threads => SessionEvent::Threads,
                Topic::Forum(forum) => SessionEvent::Forum { forum },
                Topic::Pins(channel) => SessionEvent::Pins { channel },
                Topic::Saved => SessionEvent::Saved,
                Topic::Scheduled => SessionEvent::Scheduled,
                Topic::Drafts => SessionEvent::Drafts,
                Topic::RecentSearches => SessionEvent::RecentSearches,
                Topic::Held(workspace) => SessionEvent::Held { workspace },
                Topic::Typing(channel) => SessionEvent::Typing { channel },
                Topic::ReadStates => SessionEvent::ReadStates,
                Topic::Inbox => SessionEvent::Inbox,
                Topic::NotificationPrefs => SessionEvent::NotificationPrefs,
                Topic::Uploads => SessionEvent::Uploads,
                Topic::Downloads => {
                    self.refresh_links(self.now(cx), cx);
                    SessionEvent::Downloads
                }
                Topic::FileSaves => {
                    self.saves_moved(cx);
                    SessionEvent::FileSaves
                }
                Topic::ChannelFiles(channel) => SessionEvent::ChannelFiles { channel },
                Topic::Access(workspace) => SessionEvent::Access { workspace },
                Topic::AuditLog => SessionEvent::AuditLog,
                Topic::DataRequests => SessionEvent::DataRequests,
            };
            cx.emit(event);
            self.notify_topic(topic, cx);
        }
        for notice in notices {
            let event = match notice {
                Notice::Replied(id, result) => SessionEvent::Reply(id, result),
                Notice::Arrived { .. } => continue,
                Notice::Sent { channel, local, id } => SessionEvent::Sent { channel, local, id },
                Notice::Welcomed(info) => SessionEvent::Welcome(info),
                Notice::UpdateRequired(u) => SessionEvent::UpdateRequired {
                    min_client_version: u.min_client_version,
                    release_url: u.release_url,
                },
                Notice::SignedOut(reason) => SessionEvent::SignedOut(reason),
                Notice::Alerted(alert) => SessionEvent::Alert(alert),
            };
            cx.emit(event);
        }
        for effect in effects {
            self.run(effect, cx);
        }
    }

    /// Runs one of the engine's effects.
    fn run(&mut self, effect: Effect, cx: &mut Context<Self>) {
        let (vault, base) = (self.host.vault.clone(), self.host.base_url.clone());
        match effect {
            Effect::Announce {
                text,
                urgent,
                connection,
            } => self.say(text.into(), urgent, connection, cx),
            Effect::KeepSession { account } => {
                if let (Some(vault), Some(base)) = (vault, base) {
                    vault.set_device(&base, &account.device_id);
                    if let Err(e) = vault.save(&base, &account) {
                        log_warn(&format!("keeping the session: {e}"));
                        self.keep_failed = Some(e);
                    } else {
                        // The vault holds a usable session now.
                        self.unkept = false;
                    }
                }
            }
            Effect::ForgetSession => {
                self.unkept = false;
                if let (Some(vault), Some(base)) = (vault, base)
                    && let Err(e) = vault.delete(&base)
                {
                    log_warn(&format!("forgetting the session: {e}"));
                }
            }
            Effect::ForgetAccountState => {
                if let Some(prefs) = &self.host.prefs
                    && let Err(err) = prefs.forget_account()
                {
                    log_warn(&format!("wiping the account's local state: {err}"));
                }
                // The pictures they were shown, and the bytes read for them.
                kizuna_ui_kit::media::clear(cx);
                // Their database too, if the engine held none (F-O4), and their previews.
                self.wipe_local(cx);
            }
            Effect::EndSession { account } => {
                if let Some(base) = base {
                    cx.background_executor()
                        .spawn(async move {
                            let _ =
                                kizuna_client_host_native::sign_in::sign_out(&base, &account.token);
                        })
                        .detach();
                }
            }
            Effect::Warn(text) => log_warn(&text),
            Effect::Upload {
                upload,
                source,
                ticket,
                size_bytes,
            } => self.start_upload(upload, source, ticket, size_bytes, cx),
            Effect::StopUpload { upload } => self.stop_upload(upload),
            Effect::DiscardFile { source } => self.discard_file(&source),
            Effect::SaveFile {
                file,
                path,
                filename,
                size_bytes,
            } => self.start_save(file, path, &filename, size_bytes, cx),
            Effect::StopSave { file } => self.stop_save(file),
            Effect::DownloadExport {
                request,
                into,
                size_bytes,
            } => self.start_export(request, into, size_bytes, cx),
            Effect::StopExport { request } => self.stop_export(request),
        }
    }

    /// Tells screen readers `text` (`urgent`: interrupting). The session is
    /// notified: the live region observes it.
    pub fn announce(
        &mut self,
        text: impl Into<SharedString>,
        urgent: bool,
        cx: &mut Context<Self>,
    ) {
        self.say(text.into(), urgent, false, cx);
    }

    /// Keeps `text` as the newest announcement (the oldest goes past
    /// [`crate::ANNOUNCEMENTS_KEPT`]).
    fn say(&mut self, text: SharedString, urgent: bool, connection: bool, cx: &mut Context<Self>) {
        let serial = self.announcements.back().map_or(1, |a| a.serial + 1);
        if self.announcements.len() == crate::ANNOUNCEMENTS_KEPT {
            self.announcements.pop_front();
        }
        self.announcements.push_back(Announcement {
            text,
            urgent,
            serial,
            connection,
        });
        cx.notify();
    }

    /// While "Slow down" lasts, notifies its watch each time the shown
    /// second changes, after the start (the topic's own change) and before
    /// the end (the engine's change again): the seconds in between are the
    /// binding's to draw.
    fn tick_slow_down(&mut self, cx: &mut Context<Self>) {
        let Some(left) = self.engine.slow_down(self.now(cx)) else {
            self.slow_ticker = None;
            return;
        };
        self.slow_ticker = Some(cx.spawn(async move |this, cx| {
            let mut left = left;
            loop {
                cx.background_executor().timer(next_second(left)).await;
                let still = this
                    .update(cx, |s, cx| {
                        let left = s.engine.slow_down(s.now(cx));
                        if left.is_some() {
                            s.notify_topic(Topic::SlowDown, cx);
                        }
                        left
                    })
                    .ok()
                    .flatten();
                let Some(still) = still else { return };
                left = still;
            }
        }));
    }
}

/// How long until the shown second (rounded up) changes, `left` before
/// the end.
fn next_second(left: Duration) -> Duration {
    let step = Duration::from_nanos(u64::from(left.subsec_nanos()));
    if step.is_zero() {
        Duration::from_secs(1)
    } else {
        step
    }
}
