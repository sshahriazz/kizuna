//! The member list's groups (the catalog's `member_list_groups`): members
//! under the most senior hoisted role they hold, groups in position order,
//! everyone else under "Members" last; within a group online, idle, do not
//! disturb, then offline, each by name. A grouped page (`by_group`) says
//! the groups, their order and their totals; an ungrouped one is grouped
//! here from the roles members hold.

use std::cmp::Reverse;

use kizuna_client_core::backend::{Member, MemberPage, PersonId, PresenceState, Role, RoleId};

/// The group of everyone without a hoisted role.
pub const MEMBERS: &str = "Members";

/// One heading of the member list and its members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberListGroup<'a> {
    /// The hoisted role (`None`: "Members").
    pub role_id: Option<RoleId>,
    /// The role, if loaded.
    pub role: Option<&'a Role>,
    /// The heading: the role's name, or [`MEMBERS`].
    pub label: &'a str,
    /// How many match in it (the server's count on a grouped page; those
    /// here on another).
    pub total: u32,
    /// Those of the page in it, in list order.
    pub members: Vec<&'a Member>,
}

/// `page`'s members in their groups, `roles` being the workspace's and
/// `shown` each one's presence as shown.
#[must_use]
pub fn member_list_groups<'a>(
    page: &'a MemberPage,
    roles: &'a [Role],
    shown: impl Fn(PersonId) -> PresenceState,
) -> Vec<MemberListGroup<'a>> {
    let grouped = !page.groups.is_empty();
    let group_of = |m: &Member| {
        if grouped {
            m.group
        } else {
            hoisted(roles, &m.roles)
        }
    };
    let mut heads: Vec<(Option<RoleId>, Option<u32>)> = if grouped {
        page.groups
            .iter()
            .map(|g| (g.role, Some(g.total)))
            .collect()
    } else {
        let mut seen: Vec<Option<RoleId>> = page.members.iter().map(group_of).collect();
        seen.sort_by_key(|g| {
            let position = g.and_then(|id| roles.iter().find(|r| r.id == id));
            (g.is_none(), Reverse(position.map(|r| r.position)), *g)
        });
        seen.dedup();
        seen.into_iter().map(|g| (g, None)).collect()
    };
    // Someone in a group the page didn't name goes under "Members".
    let listed = |g: Option<RoleId>, heads: &[(Option<RoleId>, Option<u32>)]| {
        if heads.iter().any(|(h, _)| *h == g) {
            g
        } else {
            None
        }
    };
    if page
        .members
        .iter()
        .any(|m| listed(group_of(m), &heads).is_none())
        && !heads.iter().any(|(h, _)| h.is_none())
    {
        heads.push((None, None));
    }
    let placed: Vec<(Option<RoleId>, &Member)> = page
        .members
        .iter()
        .map(|m| (listed(group_of(m), &heads), m))
        .collect();
    heads
        .into_iter()
        .map(|(role_id, total)| {
            let mut members: Vec<&Member> = placed
                .iter()
                .filter(|(g, _)| *g == role_id)
                .map(|(_, m)| *m)
                .collect();
            members.sort_by_cached_key(|m| (rank(shown(m.person)), name(m), m.person));
            let role = role_id.and_then(|id| roles.iter().find(|r| r.id == id));
            MemberListGroup {
                role_id,
                role,
                label: role.map_or(MEMBERS, |r| r.name.as_str()),
                total: total.unwrap_or_else(|| u32::try_from(members.len()).unwrap_or(u32::MAX)),
                members,
            }
        })
        .collect()
}

/// The most senior hoisted role among `held` (never the base role).
fn hoisted(roles: &[Role], held: &[RoleId]) -> Option<RoleId> {
    roles
        .iter()
        .filter(|r| r.hoist && !r.is_base && held.contains(&r.id))
        .max_by_key(|r| (r.position, Reverse(r.id)))
        .map(|r| r.id)
}

/// Online first, then idle, do not disturb, offline (unknown: offline).
fn rank(state: PresenceState) -> u8 {
    match state {
        PresenceState::Online => 0,
        PresenceState::Idle => 1,
        PresenceState::Dnd => 2,
        PresenceState::Offline | PresenceState::Unspecified => 3,
    }
}

/// The name a member is listed by: their nickname here, or their name.
fn name(m: &Member) -> String {
    let shown = if m.nickname.is_empty() {
        &m.display_name
    } else {
        &m.nickname
    };
    shown.to_lowercase()
}
