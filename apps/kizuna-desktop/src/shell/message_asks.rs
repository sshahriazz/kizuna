//! What a message's actions ask of the app (batch 1a; docs/04 §9.6): Reply and Edit put the
//! composer under the list in reply or edit mode, focused; Esc in the list goes back to it. The
//! main pane's list asks the shell's composer; a thread's replies ask the thread panel's own,
//! Edit on the thread's root too (as v1's thread pane did): the root is in the thread's
//! channel, which the main pane may not show.
//! An edit the composer can't keep (a message mentioning a role, @here or a channel not known
//! here) is said by the list instead. While the newcomer's rules step stands in the composer's
//! place (G26), any ask lands on the step's Agree instead of the hidden composer.

use gpui::{AnyWindowHandle, App, Context, Entity};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_feature_onboarding::RulesStepView;
use kizuna_feature_people::PeopleHost;
use kizuna_session::{ChannelId, MessageId, WorkspaceId};

/// What the composer is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageAsk {
    /// Reply to the message.
    Reply(MessageId),
    /// Edit your message.
    Edit(MessageId),
    /// Edit your message in another channel than the composer's (a thread's root).
    EditIn(ChannelId, MessageId),
    /// Focus the composer.
    Compose,
}

impl MessageAsk {
    /// What a list's `event` asks of the composer, if anything.
    #[must_use]
    pub const fn of(event: ChannelEvent) -> Option<Self> {
        match event {
            ChannelEvent::Reply(message) => Some(Self::Reply(message)),
            ChannelEvent::Edit(message) => Some(Self::Edit(message)),
            ChannelEvent::Compose => Some(Self::Compose),
            ChannelEvent::Profile { .. }
            | ChannelEvent::OpenThread(_)
            | ChannelEvent::JumpFailed => None,
        }
    }
}

/// Does `ask` with `composer` in `window`; `screen` says an edit the composer refused. While
/// `rules` (the step in the composer's place) shows, focus goes to its Agree instead.
pub fn ask_composer(
    ask: MessageAsk,
    (composer, rules): (&Entity<ComposerView>, &Entity<RulesStepView>),
    screen: Option<Entity<ChannelScreen>>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    if rules.read(cx).shown() {
        let agree = rules.read(cx).entry();
        window.focus(&agree, cx);
        return;
    }
    match ask {
        MessageAsk::Reply(message) => {
            composer.update(cx, |c, cx| c.reply_to(message, window, cx));
        }
        MessageAsk::Edit(message) | MessageAsk::EditIn(_, message) => {
            let channel = match ask {
                MessageAsk::EditIn(channel, _) => Some(channel),
                _ => None,
            };
            let took = composer.update(cx, |c, cx| c.edit_in(channel, message, window, cx));
            if !took && let Some(screen) = screen {
                screen.update(cx, |s, cx| s.refused_edit(cx));
            }
        }
        MessageAsk::Compose => composer.update(cx, |c, cx| c.focus(window, cx)),
    }
}

/// A thread's replies (`replies`, in `workspace`) ask its panel's `composer` (an edit of the
/// root too, in the root's channel), or its `rules` step while that shows, and open profiles
/// with `people`, in `window`.
pub fn wire_replies<V: 'static>(
    replies: &Entity<ChannelScreen>,
    (composer, rules): (&Entity<ComposerView>, &Entity<RulesStepView>),
    (people, workspace): (&Entity<PeopleHost>, Option<WorkspaceId>),
    window: AnyWindowHandle,
    cx: &mut Context<V>,
) {
    let (composer, rules, people) = (composer.downgrade(), rules.downgrade(), people.downgrade());
    cx.subscribe(replies, move |_, screen, event: &ChannelEvent, cx| {
        if let ChannelEvent::Profile { person, at } = *event {
            let people = people.clone();
            let _ = window.update(cx, |_, window, cx| {
                let _ = people.update(cx, |host, cx| {
                    host.open_profile(person, workspace, at, window, cx);
                });
            });
            return;
        }
        // (A thread's summary isn't drawn among its own replies.)
        let Some(ask) = MessageAsk::of(*event) else {
            return;
        };
        let thread = screen.read(cx).thread();
        let ask = match (ask, thread) {
            (MessageAsk::Edit(message), Some(t)) if t.root == Some(message) => {
                MessageAsk::EditIn(t.channel, message)
            }
            (ask, _) => ask,
        };
        let (Some(composer), Some(rules)) = (composer.upgrade(), rules.upgrade()) else {
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            ask_composer(ask, (&composer, &rules), Some(screen), window, cx);
        });
    })
    .detach();
}
