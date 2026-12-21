//! What a message's actions ask of the app (batch 1a; docs/04 §9.6): Reply and Edit put the
//! composer under the list in reply or edit mode, focused; Esc in the list goes back to it. The
//! main pane's list asks the shell's composer; a thread's replies ask the thread panel's own,
//! except Edit on the thread's root, which is in the main pane's channel: the shell's composer
//! edits it.
//! An edit the composer can't keep (a message mentioning a role, @here or a channel not known
//! here) is said by the list instead.

use gpui::{AnyWindowHandle, App, Context, Entity, WeakEntity};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_feature_people::PeopleHost;
use kizuna_session::{MessageId, WorkspaceId};

/// What the composer is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageAsk {
    /// Reply to the message.
    Reply(MessageId),
    /// Edit your message.
    Edit(MessageId),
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
            ChannelEvent::Profile { .. } | ChannelEvent::OpenThread(_) => None,
        }
    }
}

/// Does `ask` with `composer` in `window`; `screen` says an edit the composer refused.
pub fn ask_composer(
    ask: MessageAsk,
    composer: &Entity<ComposerView>,
    screen: Option<Entity<ChannelScreen>>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    match ask {
        MessageAsk::Reply(message) => {
            composer.update(cx, |c, cx| c.reply_to(message, window, cx));
        }
        MessageAsk::Edit(message) => {
            let took = composer.update(cx, |c, cx| c.edit(message, window, cx));
            if !took && let Some(screen) = screen {
                screen.update(cx, |s, cx| s.refused_edit(cx));
            }
        }
        MessageAsk::Compose => composer.update(cx, |c, cx| c.focus(window, cx)),
    }
}

/// A thread's replies (`replies`, in `workspace`) ask its panel's `composer` (an edit of the
/// root: the `main` one), and open profiles with `people`, in `window`.
pub fn wire_replies<V: 'static>(
    replies: &Entity<ChannelScreen>,
    (composer, main): (&Entity<ComposerView>, WeakEntity<ComposerView>),
    (people, workspace): (&Entity<PeopleHost>, Option<WorkspaceId>),
    window: AnyWindowHandle,
    cx: &mut Context<V>,
) {
    let (composer, people) = (composer.downgrade(), people.downgrade());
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
        let root = screen.read(cx).thread().and_then(|t| t.root);
        let asked = match ask {
            MessageAsk::Edit(message) if Some(message) == root => &main,
            _ => &composer,
        };
        let Some(composer) = asked.upgrade() else {
            return;
        };
        let _ = window.update(cx, |_, window, cx| {
            ask_composer(ask, &composer, Some(screen), window, cx);
        });
    })
    .detach();
}
