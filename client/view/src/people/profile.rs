//! A person's profile: the popover a name or avatar opens and the full profile in the right
//! panel (docs/04 §9.9 Profile popover; the sample's profile card and full profile).
//!
//! - **Topics:** [`Topic::People`] (their profile, whether it is on its way),
//!   [`Topic::Presence`] and [`Topic::Connection`] (their presence; nobody's shows while the app
//!   isn't connected), [`Topic::Account`] (who you are), and with a workspace
//!   [`Topic::Workspaces`] (its owner), [`Topic::Access`] (its roles' names) and
//!   [`Topic::Channels`] (the names of the channels in common).
//!
//! What the server answers only to the asker (their roles here, the channels you share) the
//! host keeps and hands in as arguments.

use std::sync::Arc;

use kizuna_client_core::backend::{ChannelId, PersonId, PresenceState, RoleId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::account::presence_word;
use super::times::{local_time, local_time_line};
use super::words;
use crate::ViewModel;
use crate::channel::Calendar;

/// An answer the host waits for: on its way, failed, or in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Answer<T> {
    #[default]
    Waiting,
    Failed,
    Got(T),
}

/// Whose profile, where, and what the host was told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileArgs {
    pub person: PersonId,
    /// The workspace it was opened in (roles, owner, channels in common).
    pub workspace: Option<WorkspaceId>,
    /// Now (the host's minute, Unix ms) and the person's calendar.
    pub now_ms: i64,
    pub calendar: Arc<Calendar>,
    /// The time zone the profile names and its offset now (seconds east of UTC; `None`: not a
    /// zone the host knows), as the host read it; `None` until then.
    pub zone: Option<(String, Option<i32>)>,
    /// The roles they hold in the workspace, most senior first.
    pub roles: Answer<Vec<RoleId>>,
    /// The channels of the workspace you share (the full profile only).
    pub common: Answer<Vec<ChannelId>>,
}

/// Whether the profile can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileState {
    /// On its way.
    Loading,
    /// The server didn't say who they are: not visible to you, or gone.
    Denied,
    /// Asking failed (the connection): Try again asks again.
    Failed,
    Ready,
}

/// A profile as the popover and the full profile show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileModel {
    pub person: PersonId,
    pub state: ProfileState,
    /// It is yours ("Set a status" in place of "Message").
    pub is_me: bool,
    pub name: String,
    pub picture_colour: Option<u32>,
    /// "@mei.chen · she/her" (empty: neither).
    pub handle_line: String,
    /// "@mei.chen" (empty: no username yet).
    pub username: String,
    /// "she/her" (empty: not given).
    pub pronouns: String,
    pub presence: PresenceState,
    pub presence_word: &'static str,
    /// "🎧 Heads down" (empty: none showing).
    pub status: String,
    /// What they do (empty: not given).
    pub title: String,
    /// The IANA zone their profile names (empty: not given); the host reads its offset.
    pub timezone: String,
    /// "18:20 local time, 7 hours ahead of you" (empty: no zone, or not read yet).
    pub local_time_line: String,
    /// "18:20, 7 hours ahead of you": the full profile's Local time fact.
    pub local_time_fact: String,
    /// Their most senior role's name (not the base role), once known.
    pub role: Option<String>,
    /// They own the workspace.
    pub owner: bool,
    /// The popover's name: "Mei Chen's profile".
    pub label: String,
    /// The channels you share, by name, in the list's order.
    pub common: Answer<Vec<(ChannelId, String)>>,
}

impl ViewModel for ProfileModel {
    type Args = ProfileArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        let mut topics = vec![
            Topic::Connection,
            Topic::Account,
            Topic::People,
            Topic::Presence,
        ];
        if let Some(ws) = args.workspace {
            topics.extend([Topic::Workspaces, Topic::Access(ws), Topic::Channels(ws)]);
        }
        topics
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let person = args.person;
        let people = engine.people();
        let profile = people.get(person);
        let state = match profile {
            Some(_) => ProfileState::Ready,
            None if people.pending(person) => ProfileState::Loading,
            None if people.failed(person) => ProfileState::Failed,
            None => ProfileState::Denied,
        };
        let presence = if engine.status().is_connected() {
            engine.presences().shown(person, args.now_ms)
        } else {
            PresenceState::Offline
        };
        let name = people.name(person);
        let status = profile
            .and_then(|p| p.status.as_ref())
            .filter(|s| s.shows_at(args.now_ms))
            .map(|s| words::status_line(&s.emoji, &s.text))
            .unwrap_or_default();
        let timezone = profile.map(|p| p.timezone.clone()).unwrap_or_default();
        let (local_time_line, local_time_fact) = match &args.zone {
            Some((zone, Some(offset))) if *zone == timezone && !timezone.is_empty() => {
                let (time, compared) = local_time(&args.calendar, args.now_ms, *offset);
                (
                    local_time_line(&time, &compared),
                    format!("{time}, {compared}"),
                )
            }
            _ => (String::new(), String::new()),
        };
        let role = match (&args.roles, args.workspace) {
            (Answer::Got(held), Some(ws)) => {
                engine.access().top_role(ws, held).map(|r| r.name.clone())
            }
            _ => None,
        };
        let owner = args
            .workspace
            .and_then(|ws| engine.workspaces().get(ws))
            .is_some_and(|w| w.owner_id == person);
        let common = match (&args.common, args.workspace) {
            (Answer::Got(ids), Some(ws)) => {
                let list = engine.channels().get(ws);
                let named = |id: &ChannelId| {
                    list.and_then(|l| l.channels.iter().find(|c| c.id == *id))
                        .map(|c| (*id, c.name.clone()))
                };
                Answer::Got(ids.iter().filter_map(named).collect())
            }
            (Answer::Failed, _) => Answer::Failed,
            _ => Answer::Waiting,
        };
        Self {
            person,
            state,
            is_me: engine.me() == Some(person),
            label: words::profile_of(&name),
            picture_colour: profile.and_then(|p| p.picture_colour),
            handle_line: profile
                .map(|p| words::handle_line(&p.username, &p.pronouns))
                .unwrap_or_default(),
            username: profile
                .filter(|p| !p.username.is_empty())
                .map(|p| format!("@{}", p.username))
                .unwrap_or_default(),
            pronouns: profile
                .map(|p| p.pronouns.trim().to_owned())
                .unwrap_or_default(),
            name,
            presence,
            presence_word: presence_word(presence),
            status,
            title: profile
                .map(|p| p.title.trim().to_owned())
                .unwrap_or_default(),
            timezone,
            local_time_line,
            local_time_fact,
            role,
            owner,
            common,
        }
    }
}
