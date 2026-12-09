//! A poll's [`Update`] in GPUI: topics and notices become
//! [`SessionEvent`]s, and the engine's effects run here, with what the
//! host supplies (the server's address, the vault, the state folder).

use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{Context, SharedString};
use kizuna_client_core::backend::ChannelId;
use kizuna_client_engine::{Effect, Notice, Topic, Update};
use kizuna_client_store::MessageKey;

use crate::{Announcement, Session, SessionEvent, log_warn};

impl Session {
    /// Tells views what `update` changed (each topic once, then what
    /// happened once, in order) and runs its effects.
    pub(crate) fn publish(&mut self, update: Update, cx: &mut Context<Self>) {
        let Update {
            topics,
            effects,
            notices,
            next_wake: _,
        } = update;
        let changed = !topics.is_empty() || !notices.is_empty() || !effects.is_empty();
        // What arrived live goes with its channel's change.
        let mut arrived: BTreeMap<ChannelId, Vec<MessageKey>> = BTreeMap::new();
        for notice in &notices {
            if let Notice::Arrived { channel, added } = notice {
                arrived.entry(*channel).or_default().extend(added);
            }
        }
        for topic in topics {
            let event = match topic {
                Topic::Connection => SessionEvent::Status(self.engine.status()),
                Topic::SlowDown => {
                    self.tick_slow_down(cx);
                    SessionEvent::SlowDown
                }
                Topic::Outbox => SessionEvent::Outbox,
                Topic::Account => SessionEvent::Account,
                Topic::People => SessionEvent::People,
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
            };
            cx.emit(event);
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
            };
            cx.emit(event);
        }
        for effect in effects {
            self.run(effect, cx);
        }
        if changed {
            cx.notify();
        }
    }

    /// Runs one of the engine's effects.
    fn run(&mut self, effect: Effect, cx: &mut Context<Self>) {
        let (vault, base) = (self.host.vault.clone(), self.host.base_url.clone());
        match effect {
            Effect::Announce { text, urgent } => self.announce(text, urgent, cx),
            Effect::KeepSession { account } => {
                if let (Some(vault), Some(base)) = (vault, base) {
                    vault.set_device(&base, &account.device_id);
                    if let Err(e) = vault.save(&base, &account) {
                        log_warn(&format!("keeping the session: {e}"));
                        self.keep_failed = Some(e);
                    }
                }
            }
            Effect::ForgetSession => {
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
        }
    }

    /// Tells screen readers `text` (`urgent`: interrupting).
    pub fn announce(
        &mut self,
        text: impl Into<SharedString>,
        urgent: bool,
        cx: &mut Context<Self>,
    ) {
        let serial = self.announcement.as_ref().map_or(1, |a| a.serial + 1);
        self.announcement = Some(Announcement {
            text: text.into(),
            urgent,
            serial,
        });
        cx.notify();
    }

    /// While "Slow down" lasts, redraws its countdown as the shown second
    /// changes (the engine says when it starts and ends; the seconds in
    /// between are the binding's to draw).
    fn tick_slow_down(&mut self, cx: &mut Context<Self>) {
        if self.engine.slow_down(self.now(cx)).is_none() {
            self.slow_ticker = None;
            return;
        }
        self.slow_ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                let left = this
                    .update(cx, |s, cx| {
                        cx.notify();
                        s.engine.slow_down(s.now(cx))
                    })
                    .ok()
                    .flatten();
                let Some(left) = left else { return };
                // Wake as the shown second changes.
                let step = Duration::from_nanos(u64::from(left.subsec_nanos()));
                let step = if step.is_zero() {
                    Duration::from_secs(1)
                } else {
                    step
                };
                cx.background_executor().timer(step).await;
            }
        }));
    }
}
