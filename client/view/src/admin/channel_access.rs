//! Channel access (slice 10.2; the sample's `admin.channel-access`): for the chosen channel,
//! whether it is private, who is on its list (roles most senior first, then people) and what
//! each may do there (see, post, manage), for good or until a time; and who is muted there.
//!
//! Zanzibar's way (ADR 028, the owner's decision): a channel says who sees, posts in and
//! manages it. There are no overwrites: a level is a grant to a role or a person, and the
//! levels include the ones below them.
//!
//! - **Topics:** [`Topic::Channels`] (the channels to choose from), [`Topic::Access`] (the
//!   list and the mutes, the roles' names, whether the person may manage the channel),
//!   [`Topic::People`] (people's names).

use std::sync::Arc;

use kizuna_client_core::backend::{
    AccessLevel, Allowed, ChannelAccess, ChannelId, PersonId, RoleId, Subject, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use super::words as w;
use super::{Loading, May, name_of, owns};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::people::times::when;

/// The capability that manages every channel; the channel's own word for it.
pub const MANAGE_CHANNELS: &str = "manage_channels";
pub const MANAGE: &str = "manage";
/// The channel permission muting needs.
pub const MUTE: &str = "mute";

/// Which workspace and channel, which line is selected, and the person's calendar and minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelAccessArgs {
    pub workspace: WorkspaceId,
    /// `None`: the first channel.
    pub channel: Option<ChannelId>,
    pub selected: Option<Subject>,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// A channel to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelOption {
    pub id: ChannelId,
    /// "#security".
    pub label: String,
    pub is_private: bool,
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessRow {
    pub who: Subject,
    pub name: String,
    /// "Role", "Person".
    pub kind: &'static str,
    pub level: AccessLevel,
    /// "Can post".
    pub level_label: &'static str,
    /// "For good", "Until tomorrow 09:00".
    pub until: String,
    /// "Admin, Role, Can post".
    pub a11y_label: String,
}

/// Someone muted in the channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuteRow {
    pub person: PersonId,
    pub name: String,
    /// "Until 15:00".
    pub until: String,
    /// Empty: none given.
    pub reason: String,
    /// "Priya Raman, until 15:00, spam".
    pub a11y_label: String,
}

/// A role or person that may be added to the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addable {
    pub who: Subject,
    pub name: String,
}

/// The channel access page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelAccessModel {
    pub workspace: WorkspaceId,
    pub channels: Vec<ChannelOption>,
    /// The chosen channel among them.
    pub channel: Option<usize>,
    pub state: Loading,
    pub error: Option<String>,
    pub is_private: bool,
    /// "Private: only the people and roles below can see it." or the public line.
    pub private_line: &'static str,
    pub rows: Vec<AccessRow>,
    pub selected: Option<usize>,
    /// "Muted in #security".
    pub mutes_title: String,
    pub mutes: Vec<MuteRow>,
    /// The roles not on the list yet (people are found by name).
    pub addable_roles: Vec<Addable>,
    /// Changing the list.
    pub may_manage: May,
    /// Muting and unmuting.
    pub may_mute: May,
}

impl ChannelAccessModel {
    /// The chosen channel.
    #[must_use]
    pub fn channel_id(&self) -> Option<ChannelId> {
        self.channel
            .and_then(|i| self.channels.get(i))
            .map(|c| c.id)
    }
}

/// "Can see", "Can post", "Can manage".
#[must_use]
pub fn level_label(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::See => w::CAN_SEE,
        AccessLevel::Post => w::CAN_POST,
        AccessLevel::Manage => w::CAN_MANAGE,
    }
}

/// The levels, as the radio group offers them.
pub const LEVELS: [AccessLevel; 3] = [AccessLevel::See, AccessLevel::Post, AccessLevel::Manage];

impl ViewModel for ChannelAccessModel {
    type Args = ChannelAccessArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Workspaces,
            Topic::Channels(args.workspace),
            Topic::Access(args.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let channels: Vec<ChannelOption> = engine.channels().get(ws).map_or_else(Vec::new, |l| {
            l.channels
                .iter()
                .map(|c| ChannelOption {
                    id: c.id,
                    label: format!("#{}", c.name),
                    is_private: c.is_private,
                })
                .collect()
        });
        let channel = args
            .channel
            .and_then(|id| channels.iter().position(|c| c.id == id))
            .or_else(|| (!channels.is_empty()).then_some(0));
        let chosen = channel.and_then(|i| channels.get(i));
        let access = engine.access();
        let you_own = owns(engine, ws);
        let may_in = |permission: &str| -> May {
            let Some(c) = chosen else {
                return May::yes();
            };
            if you_own || access.permissions(ws).is_none() {
                return May::yes();
            }
            match access.may_in(ws, c.id, permission) {
                Allowed::Yes => May::yes(),
                // Managing every channel covers this one too.
                _ if permission == MANAGE && May::of(engine, ws, MANAGE_CHANNELS).yes => May::yes(),
                no => May::no(no.why_not().unwrap_or(w::NOT_ALLOWED)),
            }
        };
        let list = chosen.and_then(|c| access.channel_access(c.id));
        let error = chosen.and_then(|c| {
            access
                .error(Fetch::ChannelAccess {
                    workspace: ws,
                    channel: c.id,
                })
                .map(str::to_owned)
        });
        let state = match (list, &error) {
            (Some(_), _) => Loading::Ready,
            (None, Some(_)) => Loading::Failed,
            (None, None) => Loading::Loading,
        };
        let role_name = |role: RoleId| {
            access
                .roles(ws)
                .and_then(|r| r.get(role))
                .map_or_else(|| w::UNKNOWN_ROLE.to_owned(), |r| r.name.clone())
        };
        let until = |ms: Option<i64>| match ms {
            None => w::FOR_GOOD.to_owned(),
            Some(ms) => format!("{} {}", w::UNTIL, when(&args.calendar, ms, args.now_ms)),
        };
        let rows: Vec<AccessRow> = list.map_or_else(Vec::new, |l| {
            l.entries
                .iter()
                .map(|e| {
                    let (name, kind) = match e.who {
                        Subject::Role(r) => (role_name(r), w::KIND_ROLE),
                        Subject::Person(p) => (name_of(engine, p), w::KIND_PERSON),
                    };
                    let level_label = level_label(e.level);
                    let until = until(e.until_ms);
                    let mut a11y_label = format!("{name}, {kind}, {level_label}");
                    if e.until_ms.is_some() {
                        a11y_label = format!("{a11y_label}, {}", until.to_lowercase());
                    }
                    AccessRow {
                        who: e.who,
                        name,
                        kind,
                        level: e.level,
                        level_label,
                        until,
                        a11y_label,
                    }
                })
                .collect()
        });
        let selected = args
            .selected
            .and_then(|s| rows.iter().position(|r| r.who == s));
        let mutes = list.map_or_else(Vec::new, |l| mute_rows(engine, l, &until));
        let addable_roles = access.roles(ws).map_or_else(Vec::new, |r| {
            r.roles
                .iter()
                .filter(|role| !rows.iter().any(|row| row.who == Subject::Role(role.id)))
                .map(|role| Addable {
                    who: Subject::Role(role.id),
                    name: role.name.clone(),
                })
                .collect()
        });
        let is_private =
            list.map_or_else(|| chosen.is_some_and(|c| c.is_private), |l| l.is_private);
        let mutes_title = format!(
            "{} {}",
            w::MUTED_IN,
            chosen.map_or("", |c| c.label.as_str())
        );
        let (may_manage, may_mute) = (may_in(MANAGE), may_in(MUTE));
        Self {
            workspace: ws,
            mutes_title,
            may_manage,
            may_mute,
            channels,
            channel,
            state,
            error,
            is_private,
            private_line: if is_private {
                w::PRIVATE_LINE
            } else {
                w::PUBLIC_LINE
            },
            rows,
            selected,
            mutes,
            addable_roles,
        }
    }
}

/// The mutes in force, soonest to end first.
fn mute_rows(
    engine: &Engine,
    list: &ChannelAccess,
    until: &dyn Fn(Option<i64>) -> String,
) -> Vec<MuteRow> {
    list.mutes
        .iter()
        .filter(|m| m.until_ms.is_some())
        .map(|m| {
            let name = name_of(engine, m.person);
            let until = until(m.until_ms);
            let mut a11y_label = format!("{name}, {}", until.to_lowercase());
            if !m.reason.is_empty() {
                a11y_label = format!("{a11y_label}, {}", m.reason);
            }
            MuteRow {
                person: m.person,
                name,
                until,
                reason: m.reason.clone(),
                a11y_label,
            }
        })
        .collect()
}
