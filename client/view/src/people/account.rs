//! The account strip and its presence picker (docs/04 §9.5 Account strip, §9.9 Presence
//! picker): who you are, the presence others see (offline while the app isn't connected), your
//! status, and which of the picker's rows is yours now.
//!
//! - **Topics:** [`Topic::Account`] and [`Topic::People`] (who you are, your profile and
//!   status), [`Topic::Presence`] (your presence: the strip watches you), [`Topic::Connection`]
//!   (connected or not).

use std::sync::Arc;

use kizuna_client_core::backend::{PersonId, PresenceState};
use kizuna_client_engine::{Engine, Topic};

use super::times::when;
use super::words;
use crate::ViewModel;
use crate::channel::Calendar;

/// Now (the host's minute, Unix ms) and the person's calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountArgs {
    pub now_ms: i64,
    pub calendar: Arc<Calendar>,
}

/// Which of the picker's presence rows is yours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chosen {
    Online,
    Away,
    Dnd,
    AppearOffline,
}

/// You, as the strip shows you.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountModel {
    /// Signed in (or the simulation's person); `None`: nobody, the strip is hidden.
    pub me: Option<PersonId>,
    /// Your name.
    pub name: String,
    /// Your picture's colour, if chosen.
    pub picture_colour: Option<u32>,
    /// What others see now: offline while the app isn't connected or you appear offline.
    pub shown: PresenceState,
    /// Your choice in the picker (`None`: not known yet).
    pub chosen: Option<Chosen>,
    /// The strip's second line: your status, else the presence shown.
    pub line: String,
    /// Your status, emoji and text, if one shows now.
    pub status: Option<(String, String)>,
    /// Do not disturb's row's second line: "Until 14:30", or what it does.
    pub dnd_detail: String,
    /// When the strip next changes by itself (a status clearing, do not disturb ending).
    pub wake_at_ms: Option<i64>,
}

impl AccountModel {
    /// The account button's label: "You: Ada Okafor" (the kit's avatar button adds the
    /// presence word, so it is heard as "You: Ada Okafor, online").
    #[must_use]
    pub fn button_label(&self) -> String {
        words::you(&self.name)
    }
}

impl ViewModel for AccountModel {
    type Args = AccountArgs;

    fn topics(_engine: &Engine, _args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Connection,
            Topic::Account,
            Topic::People,
            Topic::Presence,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let now = args.now_ms;
        let me = engine.me();
        let profile = me.and_then(|id| engine.people().get(id));
        let name = me.map(|id| engine.people().name(id)).unwrap_or_default();
        let mine = me.and_then(|id| engine.presences().get(id)).copied();
        let connected = engine.status().is_connected();
        let shown = match mine {
            Some(p) if connected => p.shown(now),
            Some(_) | None => PresenceState::Offline,
        };
        let chosen = mine.map(|p| match p.state {
            _ if p.invisible => Chosen::AppearOffline,
            PresenceState::Idle => Chosen::Away,
            PresenceState::Dnd if p.shown(now) == PresenceState::Dnd => Chosen::Dnd,
            _ => Chosen::Online,
        });
        let status = profile
            .and_then(|p| p.status.as_ref())
            .filter(|s| s.shows_at(now) && !(s.emoji.is_empty() && s.text.is_empty()));
        let dnd_until = mine
            .filter(|_| chosen == Some(Chosen::Dnd))
            .and_then(|p| p.dnd_until_ms);
        let dnd_detail = dnd_until.map_or_else(
            || words::DND_DETAIL.to_owned(),
            |at| words::until(&when(&args.calendar, at, now)),
        );
        let line = match status {
            Some(s) => words::status_line(&s.emoji, &s.text),
            None if !connected => words::NOT_CONNECTED_LINE.to_owned(),
            None => presence_word(shown).to_owned(),
        };
        let wake_at_ms = [status.and_then(|s| s.expires_at_ms), dnd_until]
            .into_iter()
            .flatten()
            .filter(|at| *at > now)
            .min();
        Self {
            me,
            name,
            picture_colour: profile.and_then(|p| p.picture_colour),
            shown,
            chosen,
            line,
            status: status.map(|s| (s.emoji.clone(), s.text.clone())),
            dnd_detail,
            wake_at_ms,
        }
    }
}

/// What a presence is called where people see it (the picker's words: idle is "Away").
#[must_use]
pub fn presence_word(state: PresenceState) -> &'static str {
    match state {
        PresenceState::Online => words::ONLINE,
        PresenceState::Idle => words::AWAY,
        PresenceState::Dnd => words::DND,
        PresenceState::Offline | PresenceState::Unspecified => "Offline",
    }
}
