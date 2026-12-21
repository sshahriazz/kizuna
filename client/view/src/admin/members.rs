//! Members (slices 10.1 and 10.4; the sample's `admin.members`): everyone in the workspace
//! with their roles, found by name, a page at a time; choosing someone shows what may be done
//! to them: change their roles, time them out (or end it), kick or ban them. Each control the
//! person can't use is disabled, saying why in the contract's words (the server checks again).
//!
//! The pages are the host's ([`MemberPages`], as the member list keeps them); the roles a
//! member was given here or by a push win over the page's. A member's roles can be changed
//! only while when each ends is known (pushed, or the page's ends since O8): an older server
//! sends none, and sending the set back would make a timed role permanent.
//!
//! - **Topics:** [`Topic::Access`] (the roles, the roles each holds, what the person may do),
//!   [`Topic::Workspaces`] (the owner), [`Topic::People`] (you).

use std::sync::Arc;

use kizuna_client_core::backend::access::limits::{OWNER_POSITION, PERSON_ABOVE};
use kizuna_client_core::backend::directory::limits::{KICK_YOURSELF, OWNER_NOT_KICKED};
use kizuna_client_core::backend::{HeldRole, Member, PersonId, RoleId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Access;

use super::words as w;
use super::{Loading, May, owns};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::people::MemberPages;
use crate::people::times::when;

/// The capabilities each action needs.
pub const MANAGE_ROLES: &str = "manage_roles";
pub const TIMEOUT_MEMBERS: &str = "timeout_members";
pub const KICK_MEMBERS: &str = "kick_members";
pub const BAN_MEMBERS: &str = "ban_members";

/// The pages found so far, who is chosen, and the person's calendar and minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembersArgs {
    pub pages: Arc<MemberPages>,
    pub selected: Option<PersonId>,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// A member's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRow {
    pub person: PersonId,
    pub name: String,
    /// Their username, without the "@".
    pub username: String,
    /// "Admin, Moderator"; "Member" with none.
    pub roles_line: String,
    /// The roles they hold, most senior first ("Member" with none), as chips.
    pub roles: Vec<RoleChip>,
    pub owner: bool,
    pub you: bool,
    /// "Timed out until 15:00"; empty: not.
    pub timeout_line: String,
    /// "Ada Okafor, Admin, owner, timed out until 15:00".
    pub a11y_label: String,
}

/// One of a member's roles, as a chip: its name and its colour (`0xRRGGBB`; `None`: none of
/// its own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChip {
    pub name: String,
    pub colour: Option<u32>,
}

/// A role in the chosen member's roles editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChoice {
    pub id: RoleId,
    pub name: String,
    pub held: bool,
    /// At or above the person's own most senior role.
    pub locked: bool,
}

/// What may be done to the chosen member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub person: PersonId,
    pub name: String,
    /// "Ada Okafor's roles".
    pub roles_title: String,
    pub roles: Vec<RoleChoice>,
    /// The roles they hold with when each ends (empty while the ends aren't known: then
    /// `may_roles` says no).
    pub held: Vec<HeldRole>,
    pub may_roles: May,
    pub timed_out: bool,
    pub may_timeout: May,
    pub may_kick: May,
    pub may_ban: May,
}

/// The members page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembersModel {
    pub workspace: WorkspaceId,
    pub state: Loading,
    /// "Members · 1,284".
    pub title: String,
    pub rows: Vec<MemberRow>,
    /// More past these: the list asks as it nears its end.
    pub has_more: bool,
    /// The next page failed.
    pub more_failed: bool,
    pub selected: Option<usize>,
    pub chosen: Option<Chosen>,
}

/// What a member is called here: their nickname, their name, else @username.
#[must_use]
pub fn member_name(m: &Member) -> String {
    [&m.nickname, &m.display_name]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map_or_else(|| format!("@{}", m.username), str::to_owned)
}

impl ViewModel for MembersModel {
    type Args = MembersArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::Account,
            Topic::People,
            Topic::Workspaces,
            Topic::Access(args.pages.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let pages = &args.pages;
        let ws = pages.workspace;
        let access = engine.access();
        let roles = access.roles(ws);
        let me = engine.me();
        let owner = engine.workspaces().get(ws).map(|w| w.owner_id);
        let held = |m: &Member| -> Vec<RoleId> {
            ends(access, ws, m)
                .map_or_else(|| m.roles.clone(), |h| h.iter().map(|r| r.role).collect())
        };
        let chip = |id: RoleId| {
            roles.and_then(|r| r.get(id)).map(|r| RoleChip {
                name: r.name.clone(),
                colour: r.colour,
            })
        };
        // A member with no role of their own holds the base one ("Member"), in its colour.
        let base = RoleChip {
            name: w::BASE_ROLE.to_owned(),
            colour: roles
                .and_then(|r| r.roles.iter().find(|r| r.is_base))
                .and_then(|r| r.colour),
        };
        let rows: Vec<MemberRow> = pages
            .page()
            .members
            .iter()
            .map(|m| {
                let name = member_name(m);
                let mut theirs = held(m);
                // Most senior first, as the hierarchy lists them.
                theirs.sort_by_key(|id| {
                    std::cmp::Reverse(roles.and_then(|r| r.get(*id)).map_or(0, |r| r.position))
                });
                let chips: Vec<RoleChip> = theirs.into_iter().filter_map(chip).collect();
                let chips = if chips.is_empty() {
                    vec![base.clone()]
                } else {
                    chips
                };
                let roles_line = chips
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let timeout_line = m
                    .timed_out_until_ms
                    .filter(|until| *until > args.now_ms)
                    .map(|until| {
                        format!(
                            "{} {}",
                            w::TIMED_OUT_UNTIL,
                            when(&args.calendar, until, args.now_ms)
                        )
                    })
                    .unwrap_or_default();
                let is_owner = owner == Some(m.person);
                let you = me == Some(m.person);
                let a11y_label = [
                    Some(name.clone()),
                    Some(roles_line.clone()),
                    is_owner.then(|| w::OWNER_WORD.to_owned()),
                    you.then(|| w::YOU_WORD.to_owned()),
                    (!timeout_line.is_empty()).then(|| timeout_line.to_lowercase()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
                MemberRow {
                    person: m.person,
                    name,
                    username: m.username.clone(),
                    roles: chips,
                    roles_line,
                    owner: is_owner,
                    you,
                    timeout_line,
                    a11y_label,
                }
            })
            .collect();
        let selected = args
            .selected
            .and_then(|p| rows.iter().position(|r| r.person == p));
        let you_own = owns(engine, ws);
        let mine = if you_own {
            OWNER_POSITION
        } else {
            roles.map_or(0, |r| r.my_position)
        };
        let chosen = selected
            .and_then(|i| pages.page().members.get(i).zip(rows.get(i)))
            .map(|(m, row)| {
                let theirs: Vec<RoleId> = held(m);
                let top = roles
                    .map(|r| {
                        r.roles
                            .iter()
                            .filter(|role| theirs.contains(&role.id))
                            .map(|role| role.position)
                            .max()
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                let may = |capability: &str| -> May {
                    let granted = if you_own {
                        May::yes()
                    } else {
                        May::of(engine, ws, capability)
                    };
                    if !granted.yes {
                        granted
                    } else if row.owner {
                        May::no(OWNER_NOT_KICKED)
                    } else if row.you {
                        May::no(KICK_YOURSELF)
                    } else if !you_own && top >= mine {
                        May::no(PERSON_ABOVE)
                    } else {
                        May::yes()
                    }
                };
                // `access.set_member_roles` sends the whole set, each with its end: while the
                // ends aren't known (an older server's member page has none), sending a role
                // again would make it permanent.
                let known = ends(access, ws, m);
                let ends_known = known.is_some() || m.roles.is_empty();
                let may_roles = {
                    let granted = if you_own {
                        May::yes()
                    } else {
                        May::of(engine, ws, MANAGE_ROLES)
                    };
                    if !granted.yes {
                        granted
                    } else if row.owner || (!you_own && top >= mine) {
                        May::no(PERSON_ABOVE)
                    } else if !ends_known {
                        // Say what is still there to do, if anything.
                        let acts = [TIMEOUT_MEMBERS, KICK_MEMBERS, BAN_MEMBERS];
                        if acts.iter().any(|c| may(c).yes) {
                            May::no(w::ROLE_ENDS_UNKNOWN_ACT)
                        } else {
                            May::no(w::ROLE_ENDS_UNKNOWN)
                        }
                    } else {
                        May::yes()
                    }
                };
                let choices = roles.map_or_else(Vec::new, |r| {
                    r.roles
                        .iter()
                        .filter(|role| !role.is_base)
                        .map(|role| RoleChoice {
                            id: role.id,
                            name: role.name.clone(),
                            held: theirs.contains(&role.id),
                            locked: !may_roles.yes || role.position >= mine,
                        })
                        .collect()
                });
                Chosen {
                    person: m.person,
                    roles_title: format!("{}{}", row.name, w::ROLES_OF),
                    name: row.name.clone(),
                    roles: choices,
                    held: known.unwrap_or_default(),
                    may_roles,
                    timed_out: !row.timeout_line.is_empty(),
                    may_timeout: may(TIMEOUT_MEMBERS),
                    may_kick: may(KICK_MEMBERS),
                    may_ban: may(BAN_MEMBERS),
                }
            });
        let state = match (pages.loaded(), pages.failed()) {
            (true, _) => Loading::Ready,
            (false, true) => Loading::Failed,
            (false, false) => Loading::Loading,
        };
        Self {
            workspace: ws,
            state,
            title: format!("{} · {}", w::MEMBERS, w::number(pages.page().total.into())),
            has_more: pages.loaded() && pages.has_more(),
            more_failed: pages.loaded() && pages.failed(),
            rows,
            selected,
            chosen,
        }
    }
}

/// When each of `m`'s roles ends: a push's first, else the member page's (O8); `None` when
/// neither says (an older server).
fn ends(access: &Access, ws: WorkspaceId, m: &Member) -> Option<Vec<HeldRole>> {
    access
        .held_known(ws, m.person)
        .map(<[HeldRole]>::to_vec)
        .or_else(|| m.held())
}

impl Chosen {
    /// The whole set to send as `role` is given (`on`) or taken: the others as they are, each
    /// with its end, and a role given here for good. A role whose end is at or before
    /// `now_ms` is left out: it has lapsed on the server, which refuses a set naming it.
    #[must_use]
    pub fn roles_with(&self, role: RoleId, on: bool, now_ms: i64) -> Vec<HeldRole> {
        let until = |id: RoleId| {
            self.held
                .iter()
                .find(|h| h.role == id)
                .and_then(|h| h.until_ms)
        };
        self.roles
            .iter()
            .filter(|r| if r.id == role { on } else { r.held })
            .map(|r| HeldRole {
                role: r.id,
                until_ms: if r.id == role { None } else { until(r.id) },
            })
            .filter(|h| h.until_ms.is_none_or(|until| until > now_ms))
            .collect()
    }
}
