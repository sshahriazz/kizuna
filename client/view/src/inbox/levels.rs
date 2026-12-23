//! Notification levels (13.3; docs/04 §9.5 "Notifications: `bell`
//! (`bell-off` while muted), opening the level menu"): which alerts a
//! channel, a workspace or everywhere takes, as a menu or a radio group
//! shows them, the sample's words. A channel or workspace may follow the
//! next scope ("Use default", its second line saying what that is now);
//! everywhere's falls back to mentions and direct messages.
//!
//! - **Topics:** [`Topic::NotificationPrefs`] only.

use kizuna_client_core::backend::{
    ChannelId, Level, LevelPref, NotificationPref, NotificationPrefs, PrefScope, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

use super::words;
use crate::ViewModel;
use crate::channel::Minute;
use crate::channel_list::mute_ends;

/// Whose level, and when (a mute until a time ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LevelArgs {
    pub scope: PrefScope,
    /// A channel's workspace (`None`: a DM, or not a channel).
    pub workspace: Option<WorkspaceId>,
    pub now: Minute,
}

/// One choice.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelOption {
    pub level: Level,
    pub label: &'static str,
    /// "Use default"'s: the level it stands for now.
    pub detail: Option<&'static str>,
    pub chosen: bool,
}

/// A scope's level.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelsModel {
    pub scope: PrefScope,
    /// The choices, in order: "Use default" first unless everywhere's.
    pub options: Vec<LevelOption>,
    /// Which one is chosen.
    pub chosen: Option<usize>,
    /// The preferences have come (until then the menu shows what they
    /// would be by default).
    pub loaded: bool,
    /// A channel that alerts nothing now (muted, or its level is nothing):
    /// `bell-off`.
    pub muted: bool,
    /// When a timed mute in force ends for a model built per minute (Unix
    /// ms, the start of a minute): the view builds again then.
    pub mute_ends_ms: Option<i64>,
}

/// A level's name.
#[must_use]
pub const fn label(level: Level) -> &'static str {
    match level {
        Level::Default => words::USE_DEFAULT,
        Level::All => words::LEVEL_ALL,
        Level::Mentions => words::LEVEL_MENTIONS,
        Level::Nothing => words::LEVEL_NOTHING,
    }
}

/// The level a scope falls back to when it sets none.
fn fallback(prefs: &NotificationPrefs, scope: PrefScope, workspace: Option<WorkspaceId>) -> Level {
    let next = match scope {
        PrefScope::Global => [None, None],
        PrefScope::Workspace(_) => [Some(PrefScope::Global), None],
        PrefScope::Channel(_) => [workspace.map(PrefScope::Workspace), Some(PrefScope::Global)],
    };
    next.into_iter()
        .flatten()
        .map(|s| prefs.level_of(s))
        .find(|l| *l != Level::Default)
        .unwrap_or(Level::Mentions)
}

impl ViewModel for LevelsModel {
    type Args = LevelArgs;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![Topic::NotificationPrefs]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.notifications();
        let prefs = store.prefs();
        let set = prefs.level_of(args.scope);
        let fallback = fallback(prefs, args.scope, args.workspace);
        let levels: &[Level] = match args.scope {
            PrefScope::Global => &[Level::All, Level::Mentions, Level::Nothing],
            _ => &[Level::Default, Level::All, Level::Mentions, Level::Nothing],
        };
        // Everywhere's unset level is mentions.
        let shown = match (args.scope, set) {
            (PrefScope::Global, Level::Default) => Level::Mentions,
            _ => set,
        };
        let options: Vec<LevelOption> = levels
            .iter()
            .map(|&level| LevelOption {
                level,
                label: label(level),
                detail: (level == Level::Default).then(|| label(fallback)),
                chosen: level == shown,
            })
            .collect();
        let muted = match args.scope {
            PrefScope::Channel(channel) => {
                store.channel_muted(channel, args.workspace, args.now.unix_ms())
            }
            _ => false,
        };
        Self {
            scope: args.scope,
            chosen: options.iter().position(|o| o.chosen),
            options,
            loaded: store.prefs_loaded(),
            muted,
            mute_ends_ms: mute_ends(engine, args.now.unix_ms()),
        }
    }
}

/// The change that sets `scope`'s level to `level` (Use default: back to
/// the next scope's). Choosing to be told about something ends the scope's
/// own mute in force at `now_ms` too, timed or not: with it the choice
/// would do nothing until the mute ended (G64).
#[must_use]
pub fn change(
    prefs: &NotificationPrefs,
    scope: PrefScope,
    level: Level,
    now_ms: i64,
) -> NotificationPrefs {
    let muted = prefs
        .mutes
        .iter()
        .any(|m| m.scope == scope && m.in_force(now_ms));
    let unmute = NotificationPref {
        scope,
        muted: false,
        muted_until_ms: 0,
    };
    NotificationPrefs {
        mutes: Vec::from_iter((muted && level != Level::Nothing).then_some(unmute)),
        levels: vec![LevelPref { scope, level }],
        ..NotificationPrefs::default()
    }
}

/// A channel's level menu's arguments.
#[must_use]
pub const fn channel(channel: ChannelId, workspace: Option<WorkspaceId>, now: Minute) -> LevelArgs {
    LevelArgs {
        scope: PrefScope::Channel(channel),
        workspace,
        now,
    }
}
