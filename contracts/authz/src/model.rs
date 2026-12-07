//! The permission model as plain Rust: the rules of `schema.zed` over the
//! facts Postgres keeps. It is the spec SpiceDB's answers are checked
//! against (`tests/spicedb.rs`, and the property tests of slice 10.2), the
//! engine of the in-memory authorizer unit tests use, and
//! [`Model::tuples`] is how the facts become relationships.

use std::collections::{BTreeMap, BTreeSet};

use crate::tuple::{self, Subject, Tuple};
use crate::{Capability, ChannelPermission, Rule};

/// A role (a group of people).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub id: String,
    /// The workspace's base role, held by every member.
    pub base: bool,
    /// Who else holds it, and until when (`None`: for good).
    pub members: BTreeMap<String, Option<i64>>,
}

/// A grant or an access entry: who, and until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub subject: Subject,
    pub until_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub owner: String,
    pub members: BTreeSet<String>,
    pub banned: BTreeSet<String>,
    /// Timed out until (Unix ms).
    pub timed_out: BTreeMap<String, i64>,
    /// Newcomers who haven't agreed to the rules yet (10.6).
    pub awaiting_rules: BTreeSet<String>,
    pub roles: Vec<Role>,
    pub grants: Vec<(Capability, Entry)>,
}

/// A channel, a thread (`parent`) or a DM / group DM (`participants`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub workspace: Option<String>,
    pub parent: Option<String>,
    pub participants: BTreeSet<String>,
    pub access: Vec<(Rule, Entry)>,
    /// Muted until (Unix ms).
    pub muted: BTreeMap<String, i64>,
}

/// Every fact that decides a permission.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    pub workspaces: Vec<Workspace>,
    pub channels: Vec<Channel>,
}

fn live(until: Option<i64>, now_ms: i64) -> bool {
    until.is_none_or(|u| u > now_ms)
}

impl Workspace {
    fn active(&self, user: &str) -> bool {
        self.members.contains(user) && !self.banned.contains(user)
    }

    fn timed_out(&self, user: &str, now_ms: i64) -> bool {
        self.timed_out.get(user).is_some_and(|u| *u > now_ms)
    }

    fn holds(&self, role: &str, user: &str, now_ms: i64) -> bool {
        self.roles.iter().any(|r| {
            r.id == role
                && ((r.base && self.members.contains(user))
                    || r.members.get(user).is_some_and(|u| live(*u, now_ms)))
        })
    }

    /// `entry` covers `user` (now).
    fn covers(&self, entry: &Entry, user: &str, now_ms: i64) -> bool {
        live(entry.until_ms, now_ms)
            && match &entry.subject {
                Subject::User(u) => u == user,
                Subject::Role(r) => self.holds(r, user, now_ms),
            }
    }

    /// `user` may do `capability` here.
    #[must_use]
    pub fn can(&self, capability: Capability, user: &str, now_ms: i64) -> bool {
        self.owner == user
            || (self.active(user)
                && !self.timed_out(user, now_ms)
                && self
                    .grants
                    .iter()
                    .any(|(c, e)| *c == capability && self.covers(e, user, now_ms)))
    }
}

impl Model {
    fn workspace(&self, id: &str) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.id == id)
    }

    fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == id)
    }

    /// `user` may do `capability` in `workspace`.
    #[must_use]
    pub fn can(&self, user: &str, capability: Capability, workspace: &str, now_ms: i64) -> bool {
        self.workspace(workspace)
            .is_some_and(|w| w.can(capability, user, now_ms))
    }

    /// `user` has `permission` in `channel`.
    #[must_use]
    pub fn allowed(
        &self,
        user: &str,
        permission: ChannelPermission,
        channel: &str,
        now_ms: i64,
    ) -> bool {
        self.channel_permissions(user, channel, now_ms)
            .contains(&permission)
    }

    /// Everything `user` has in `channel`, computed as the schema does:
    /// each permission over the ones before it, a thread's parent's
    /// included.
    #[must_use]
    pub fn channel_permissions(
        &self,
        user: &str,
        channel: &str,
        now_ms: i64,
    ) -> BTreeSet<ChannelPermission> {
        self.permissions_at(user, channel, now_ms, 0)
    }

    fn permissions_at(
        &self,
        user: &str,
        channel: &str,
        now_ms: i64,
        depth: u8,
    ) -> BTreeSet<ChannelPermission> {
        use ChannelPermission as P;
        let Some(ch) = self.channel(channel) else {
            return BTreeSet::new();
        };
        let parent = match &ch.parent {
            Some(p) if depth < 8 => self.permissions_at(user, p, now_ms, depth + 1),
            _ => BTreeSet::new(),
        };
        let participant = ch.participants.contains(user);
        let ws = ch.workspace.as_deref().and_then(|w| self.workspace(w));
        let active = ws.is_some_and(|w| w.active(user));
        let timed_out = ws.is_some_and(|w| w.timed_out(user, now_ms));
        // Rules screening (10.6) takes what a timeout takes from a channel.
        let awaiting = ws.is_some_and(|w| w.awaiting_rules.contains(user));
        let muted = ch.muted.get(user).is_some_and(|u| *u > now_ms);
        let can = |c| ws.is_some_and(|w| w.can(c, user, now_ms));
        let listed = |rule| {
            ws.is_some_and(|w| {
                ch.access
                    .iter()
                    .any(|(r, e)| *r == rule && w.covers(e, user, now_ms))
            })
        };
        let from_parent = |p| parent.contains(&p);

        let manage = from_parent(P::Manage)
            || can(Capability::ManageChannels)
            || (listed(Rule::Manager) && active && !timed_out);
        let view =
            from_parent(P::View) || participant || manage || (listed(Rule::Viewer) && active);
        let post = from_parent(P::Post)
            || participant
            || manage
            || (view && listed(Rule::Poster) && !timed_out && !awaiting && !muted);
        // Members only: a thread's own (empty) mutes mustn't let a muted
        // member react there; its parent's answer covers it.
        let react = from_parent(P::React)
            || participant
            || (view && active && !timed_out && !awaiting && !muted);
        let manage_messages =
            from_parent(P::ManageMessages) || manage || (view && can(Capability::ManageMessages));
        let pin = from_parent(P::Pin)
            || participant
            || manage_messages
            || (post && can(Capability::PinMessages));
        let mention_everyone =
            from_parent(P::MentionEveryone) || manage || (post && can(Capability::MentionEveryone));
        let mute = from_parent(P::Mute) || manage || (view && can(Capability::TimeoutMembers));

        [
            (P::Manage, manage),
            (P::View, view),
            (P::Post, post),
            (P::React, react),
            (P::ManageMessages, manage_messages),
            (P::Pin, pin),
            (P::MentionEveryone, mention_everyone),
            (P::Mute, mute),
        ]
        .into_iter()
        .filter_map(|(p, has)| has.then_some(p))
        .collect()
    }

    /// The relationships these facts are in SpiceDB.
    #[must_use]
    pub fn tuples(&self) -> Vec<Tuple> {
        let mut out = Vec::new();
        for ws in &self.workspaces {
            out.push(tuple::owner(&ws.id, &ws.owner));
            out.extend(ws.members.iter().map(|u| tuple::member(&ws.id, u)));
            out.extend(ws.banned.iter().map(|u| tuple::banned(&ws.id, u)));
            out.extend(
                ws.timed_out
                    .iter()
                    .map(|(u, until)| tuple::timed_out(&ws.id, u, *until)),
            );
            out.extend(
                ws.awaiting_rules
                    .iter()
                    .map(|u| tuple::awaiting_rules(&ws.id, u)),
            );
            for role in &ws.roles {
                if role.base {
                    out.push(tuple::base_role(&role.id, &ws.id));
                }
                out.extend(
                    role.members
                        .iter()
                        .map(|(u, until)| tuple::role_member(&role.id, u).until(*until)),
                );
            }
            out.extend(
                ws.grants
                    .iter()
                    .map(|(c, e)| tuple::grant(&ws.id, *c, &e.subject).until(e.until_ms)),
            );
        }
        for ch in &self.channels {
            if let Some(ws) = &ch.workspace {
                out.push(tuple::channel_workspace(&ch.id, ws));
            }
            if let Some(parent) = &ch.parent {
                out.push(tuple::thread_parent(&ch.id, parent));
            }
            out.extend(
                ch.participants
                    .iter()
                    .map(|u| tuple::participant(&ch.id, u)),
            );
            out.extend(
                ch.access
                    .iter()
                    .map(|(r, e)| tuple::access(&ch.id, *r, &e.subject).until(e.until_ms)),
            );
            out.extend(
                ch.muted
                    .iter()
                    .map(|(u, until)| tuple::muted(&ch.id, u, *until)),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChannelPermission as P;

    fn entry(subject: Subject) -> Entry {
        Entry {
            subject,
            until_ms: None,
        }
    }

    fn user(u: &str) -> Subject {
        Subject::User(u.into())
    }

    fn role(r: &str) -> Subject {
        Subject::Role(r.into())
    }

    /// Olu owns the workspace; Ada moderates; Bo and Cy are members; Cy is
    /// timed out until 2 000. #general is open, #news is posted in by
    /// moderators, #secret is Bo's alone (and Lina's until 1 500, shared on
    /// the fly), #t is a thread of #secret, and #dm is Ada and Bo's.
    fn model() -> Model {
        Model {
            workspaces: vec![Workspace {
                id: "w".into(),
                owner: "olu".into(),
                members: ["olu", "ada", "bo", "cy", "lina"].map(String::from).into(),
                banned: BTreeSet::new(),
                timed_out: BTreeMap::from([("cy".into(), 2_000)]),
                awaiting_rules: BTreeSet::new(),
                roles: vec![
                    Role {
                        id: "member".into(),
                        base: true,
                        members: BTreeMap::new(),
                    },
                    Role {
                        id: "mods".into(),
                        base: false,
                        members: BTreeMap::from([("ada".into(), None)]),
                    },
                ],
                grants: vec![
                    (Capability::ManageMessages, entry(role("mods"))),
                    (Capability::TimeoutMembers, entry(role("mods"))),
                    (Capability::PinMessages, entry(role("member"))),
                ],
            }],
            channels: vec![
                Channel {
                    id: "general".into(),
                    workspace: Some("w".into()),
                    access: vec![
                        (Rule::Viewer, entry(role("member"))),
                        (Rule::Poster, entry(role("member"))),
                    ],
                    ..Channel::default()
                },
                Channel {
                    id: "news".into(),
                    workspace: Some("w".into()),
                    access: vec![
                        (Rule::Viewer, entry(role("member"))),
                        (Rule::Poster, entry(role("mods"))),
                    ],
                    ..Channel::default()
                },
                Channel {
                    id: "secret".into(),
                    workspace: Some("w".into()),
                    access: vec![
                        (Rule::Viewer, entry(user("bo"))),
                        (Rule::Poster, entry(user("bo"))),
                        (
                            Rule::Viewer,
                            Entry {
                                subject: user("lina"),
                                until_ms: Some(1_500),
                            },
                        ),
                    ],
                    muted: BTreeMap::from([("bo".into(), 1_200)]),
                    ..Channel::default()
                },
                Channel {
                    id: "t".into(),
                    parent: Some("secret".into()),
                    ..Channel::default()
                },
                Channel {
                    id: "dm".into(),
                    participants: ["ada", "bo"].map(String::from).into(),
                    ..Channel::default()
                },
            ],
        }
    }

    #[test]
    fn the_rules_in_cases() {
        let m = model();
        let at = 1_000;
        let has = |u: &str, p, c: &str| m.allowed(u, p, c, at);
        // The owner: everything, private channels too.
        assert!(has("olu", P::Manage, "secret") && has("olu", P::Post, "secret"));
        // Everyone in #general; only moderators post in #news.
        assert!(has("bo", P::Post, "general") && has("bo", P::Pin, "general"));
        assert!(has("bo", P::View, "news") && !has("bo", P::Post, "news"));
        assert!(has("ada", P::Post, "news") && has("ada", P::ManageMessages, "news"));
        assert!(has("bo", P::React, "news"), "anyone who sees can react");
        // Private: who it lists; shared with Lina until 1 500.
        assert!(!has("ada", P::View, "secret"));
        assert!(has("lina", P::View, "secret"));
        assert!(
            !m.allowed("lina", P::View, "secret", 1_600),
            "the share ended"
        );
        // Bo is muted in #secret until 1 200: sees, can't post or react.
        assert!(has("bo", P::View, "secret") && !has("bo", P::Post, "secret"));
        assert!(!has("bo", P::React, "secret"));
        assert!(m.allowed("bo", P::Post, "secret", 1_300));
        // A thread is its channel.
        assert_eq!(
            m.channel_permissions("bo", "t", at),
            m.channel_permissions("bo", "secret", at)
        );
        // Timed out: look and read only, until it ends.
        assert!(has("cy", P::View, "general") && !has("cy", P::Post, "general"));
        assert!(m.allowed("cy", P::Post, "general", 3_000));
        // DMs: their participants.
        assert!(has("ada", P::Post, "dm") && !has("olu", P::View, "dm"));
        // Workspace capabilities.
        assert!(m.can("ada", Capability::TimeoutMembers, "w", at));
        assert!(!m.can("bo", Capability::TimeoutMembers, "w", at));
        assert!(m.can("olu", Capability::ManageCompliance, "w", at));
        assert!(has("ada", P::Mute, "general") && !has("bo", P::Mute, "general"));
    }

    #[test]
    fn a_ban_takes_everything_in_the_workspace() {
        let mut m = model();
        m.workspaces[0].banned.insert("ada".into());
        assert!(m.channel_permissions("ada", "general", 0).is_empty());
        assert!(!m.can("ada", Capability::ManageMessages, "w", 0));
        assert!(
            m.allowed("ada", P::Post, "dm", 0),
            "DMs aren't the workspace's"
        );
    }

    #[test]
    fn a_newcomer_reads_but_waits_to_post_until_they_agree() {
        let mut m = model();
        m.workspaces[0].awaiting_rules.insert("bo".into());
        let has = |p| m.allowed("bo", p, "general", 0);
        assert!(has(P::View));
        assert!(!has(P::Post) && !has(P::React) && !has(P::Pin));
        assert!(!m.allowed("bo", P::Post, "secret", 0));
        assert!(m.allowed("bo", P::View, "secret", 0));
        m.workspaces[0].awaiting_rules.clear();
        assert!(m.allowed("bo", P::React, "general", 0));
        let mut m = model();
        m.workspaces[0].awaiting_rules.insert("ada".into());
        assert!(
            m.allowed("ada", P::Post, "dm", 0),
            "DMs aren't the workspace's"
        );
        assert!(
            m.tuples()
                .iter()
                .any(|t| t.to_string() == "workspace:w#awaiting_rules@user:ada")
        );
    }

    #[test]
    fn facts_become_relationships() {
        let tuples: Vec<String> = model().tuples().iter().map(ToString::to_string).collect();
        for expected in [
            "workspace:w#owner@user:olu",
            "workspace:w#timed_out@user:cy until 2000",
            "role:member#member@workspace:w#member",
            "role:mods#member@user:ada",
            "workspace:w#manage_messages_grant@role:mods#member",
            "channel:general#viewer@role:member#member",
            "channel:secret#viewer@user:lina until 1500",
            "channel:secret#muted@user:bo until 1200",
            "channel:t#parent@channel:secret",
            "channel:dm#participant@user:ada",
        ] {
            assert!(tuples.contains(&expected.to_owned()), "{expected}");
        }
    }
}
