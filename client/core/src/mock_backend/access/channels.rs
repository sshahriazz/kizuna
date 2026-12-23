//! A channel's access and mutes (slices 5.2, 10.2;
//! `apps/kizuna/src/workspaces/channel_access.rs`, `channel_mutes.rs`):
//! who sees, posts in and manages it, and who is muted there, checked in
//! the server's order.

use kizuna_contract_access::{self as contract, channel_access as editor, roles};

use kizuna_contract_conversation::Posters;

use super::{MockBackend, live, no_channel};
use crate::backend::{
    AccessLevel, AccessReply, ApiError, Channel, ChannelAccess, ChannelAccessChange,
    ChannelAccessEntry, ChannelId, ChannelMute, ErrorCode, PersonId, Subject, Workspace,
    WorkspaceId,
};
use crate::mock::ME_ID;
use crate::mock_backend::directory::{forbidden, invalid};

impl MockBackend {
    /// `channel` and its workspace (one of the mock person's), its list
    /// made the first time; or the server's `NOT_FOUND`.
    pub(super) fn channel_of(
        &mut self,
        channel: ChannelId,
    ) -> Result<(Workspace, Channel), ApiError> {
        let (w, c, posters) = self
            .workspaces
            .iter()
            .find_map(|w| {
                let structure = self.channels.get(&w.id)?;
                let (c, posters) = structure.channels.iter().find(|(c, _)| c.id == channel)?;
                Some((w.clone(), c.clone(), *posters))
            })
            .ok_or_else(no_channel)?;
        self.access.ensure(&mut self.rng, &w);
        self.make_list(&w, c.id, posters);
        Ok((w, c))
    }

    /// `channel` (one the mock person can see) and its workspace; or the
    /// server's `NOT_FOUND`.
    pub(super) fn visible_channel(
        &mut self,
        channel: ChannelId,
    ) -> Result<(Workspace, Channel), ApiError> {
        let (w, c) = self.channel_of(channel)?;
        if self.level_in(&w, channel, ME_ID).is_none() {
            return Err(no_channel());
        }
        Ok((w, c))
    }

    /// `channel`'s list, from its making or its template, unless it has
    /// one.
    pub(super) fn make_list(&mut self, w: &Workspace, channel: ChannelId, posters: Posters) {
        let Some([base, moderators, admins]) = self.access.defaults.get(&w.id).copied() else {
            return;
        };
        if self.access.lists.contains_key(&channel) {
            return;
        }
        let entry = |who, level| ChannelAccessEntry {
            who,
            level,
            until_ms: None,
        };
        let (role, person) = (Subject::Role, Subject::Person);
        let list = match (self.access.made.get(&channel), posters) {
            // An announcement channel: Moderators and Admins post, and its
            // maker; a private one's people see it.
            (Some((maker, None)), Posters::Moderators) => vec![
                entry(role(base), AccessLevel::See),
                entry(role(moderators), AccessLevel::Post),
                entry(role(admins), AccessLevel::Post),
                entry(person(*maker), AccessLevel::Manage),
            ],
            (Some((maker, None)), _) => vec![
                entry(role(base), AccessLevel::Post),
                entry(person(*maker), AccessLevel::Manage),
            ],
            (Some((maker, Some(people))), _) => people
                .iter()
                .map(|p| {
                    let level = match posters {
                        _ if p == maker => AccessLevel::Manage,
                        Posters::Moderators => AccessLevel::See,
                        _ => AccessLevel::Post,
                    };
                    entry(person(*p), level)
                })
                .collect(),
            (None, Posters::Everyone) => vec![entry(role(base), AccessLevel::Post)],
            (None, Posters::Moderators) => vec![
                entry(role(base), AccessLevel::See),
                entry(role(moderators), AccessLevel::Post),
                entry(role(admins), AccessLevel::Post),
            ],
            (None, Posters::Admins) => vec![
                entry(role(base), AccessLevel::See),
                entry(role(admins), AccessLevel::Post),
            ],
            (None, Posters::ModeratorsOnly) => vec![
                entry(role(moderators), AccessLevel::Post),
                entry(role(admins), AccessLevel::Post),
            ],
        };
        self.access.lists.insert(channel, list);
    }

    /// `person`'s level in `channel` of `w` (its list made already): those
    /// who manage every channel manage it; else the best of their own
    /// entry and their roles' (`None`: they can't see it). Timed out, a
    /// manager by name only posts.
    pub(super) fn level_in(
        &self,
        w: &Workspace,
        channel: ChannelId,
        person: PersonId,
    ) -> Option<AccessLevel> {
        if self.can(w, person, "manage_channels") {
            return Some(AccessLevel::Manage);
        }
        if !self.in_ws(w, person) {
            return None;
        }
        let held = self.held_now(w, person);
        let level = self
            .access
            .lists
            .get(&channel)?
            .iter()
            .filter(|e| live(e.until_ms, self.now_ms))
            .filter(|e| match e.who {
                Subject::Person(p) => p == person,
                Subject::Role(r) => held.contains(&r),
            })
            .map(|e| e.level)
            .max()?;
        if level == AccessLevel::Manage && self.timed_out(w.id, person).is_some() {
            return Some(AccessLevel::Post);
        }
        Some(level)
    }

    /// `channel` (one the mock person sees) when they manage it.
    fn managed(&mut self, channel: ChannelId) -> Result<(Workspace, Channel), ApiError> {
        let (w, c) = self.visible_channel(channel)?;
        if self.level_in(&w, channel, ME_ID) != Some(AccessLevel::Manage) {
            return Err(forbidden(contract::NO_MANAGE_CHANNEL));
        }
        Ok((w, c))
    }

    /// Whether the mock person may mute people in `channel` (seen): its
    /// managers, and those who may time members out.
    fn may_mute(&self, w: &Workspace, channel: ChannelId) -> bool {
        self.level_in(w, channel, ME_ID) == Some(AccessLevel::Manage)
            || self.can(w, ME_ID, "timeout_members")
    }

    /// Someone who can be on `w`'s lists: a member, or one of its roles.
    fn on_list(&self, w: &Workspace, who: Subject) -> Result<(), ApiError> {
        match who {
            Subject::Person(p) if !self.in_ws(w, p) => Err(invalid(contract::NOT_THEIR_WORKSPACE)),
            Subject::Role(r) if !self.roles_of(w.id).iter().any(|x| x.id == r) => {
                Err(ApiError::new(ErrorCode::NotFound, roles::NO_SUCH_ROLE))
            }
            Subject::Person(_) | Subject::Role(_) => Ok(()),
        }
    }

    /// Refuses a change to the entry of the owner, or of someone or a role
    /// more senior than the mock person (the owner may change any).
    fn below(&self, w: &Workspace, who: Subject) -> Result<(), ApiError> {
        if w.owner_id == ME_ID {
            return Ok(());
        }
        let mine = self.position(w, ME_ID);
        let above = match who {
            Subject::Person(p) => p == w.owner_id || self.position(w, p) > mine,
            Subject::Role(r) => self
                .roles_of(w.id)
                .iter()
                .any(|x| x.id == r && !x.is_base && x.position > mine),
        };
        if above {
            Err(forbidden(contract::ACCESS_ABOVE))
        } else {
            Ok(())
        }
    }

    /// `channel`'s list as kept (made already), whether it is private (the
    /// base role doesn't see it) and how many people it names.
    pub(super) fn list_of(&self, w: &Workspace, channel: ChannelId) -> ChannelAccess {
        let entries: Vec<ChannelAccessEntry> = self
            .access
            .lists
            .get(&channel)
            .into_iter()
            .flatten()
            .filter(|e| live(e.until_ms, self.now_ms))
            .copied()
            .collect();
        let base = self.access.defaults.get(&w.id).map(|[base, ..]| *base);
        let public = entries
            .iter()
            .any(|e| base.is_some_and(|b| e.who == Subject::Role(b)));
        let mut mutes: Vec<ChannelMute> = self
            .access
            .mutes
            .iter()
            .filter(|m| m.channel == channel && live(m.until_ms, self.now_ms))
            .cloned()
            .collect();
        mutes.sort_by_key(|m| (m.until_ms, m.person));
        ChannelAccess {
            workspace: w.id,
            channel,
            is_private: !public,
            entries,
            mutes,
        }
    }

    /// `access.set_channel_access` (`level`), or `remove_channel_access`
    /// (`None`): the end first, then the channel (seen, managed), whom
    /// (on its lists, below the mock person). A change to a role's may
    /// change everyone's permissions; a person's, theirs.
    pub(super) fn set_channel_access(
        &mut self,
        channel: ChannelId,
        who: Subject,
        level: Option<AccessLevel>,
        until_ms: Option<i64>,
    ) -> Result<AccessReply, ApiError> {
        let until_ms = match level {
            Some(_) => self.until(until_ms)?,
            None => None,
        };
        let (w, c) = self.managed(channel)?;
        self.on_list(&w, who)?;
        self.below(&w, who)?;
        let mut list = self.list_of(&w, c.id);
        let mut change = ChannelAccessChange {
            workspace: w.id,
            channel: c.id,
            who,
            level,
            member_count: 0,
            until_ms,
            is_private: list.is_private,
        };
        let changed = list.apply(&change);
        self.access.lists.insert(c.id, list.entries);
        let now = self.list_of(&w, c.id);
        change.member_count = self.listed_people(w.id, &now.entries);
        change.is_private = now.is_private;
        self.as_listed(&w, c.id, change.is_private, change.member_count);
        self.affecting(w.id, who, changed);
        Ok(AccessReply::ChannelAccessChanged(change))
    }

    /// `access.set_channel_access`, only adding: someone on the list keeps
    /// their level and end.
    pub(super) fn add_to_channel(
        &mut self,
        channel: ChannelId,
        person: PersonId,
        level: AccessLevel,
    ) -> Result<AccessReply, ApiError> {
        let who = Subject::Person(person);
        let (w, c) = self.managed(channel)?;
        let kept = self
            .list_of(&w, c.id)
            .entries
            .into_iter()
            .find(|e| e.who == who);
        let (level, until_ms) = kept.map_or((level, None), |e| (e.level, e.until_ms));
        self.set_channel_access(channel, who, Some(level), until_ms)
    }

    /// How many people `entries` name, as the server counts them: by
    /// name, or holding one of their roles (the base role is everyone's,
    /// and isn't counted).
    fn listed_people(&self, workspace: WorkspaceId, entries: &[ChannelAccessEntry]) -> u32 {
        let mut people: Vec<PersonId> = entries.iter().filter_map(|e| e.who.person()).collect();
        for role in entries.iter().filter_map(|e| e.who.role()) {
            people.extend(
                self.access
                    .held
                    .iter()
                    .filter(|((ws, _), held)| {
                        *ws == workspace
                            && held
                                .iter()
                                .any(|h| h.role == role && live(h.until_ms, self.now_ms))
                    })
                    .map(|((_, person), _)| *person),
            );
        }
        people.sort_unstable();
        people.dedup();
        u32::try_from(people.len()).unwrap_or(u32::MAX)
    }

    /// The sidebar's channel as its list now says: private or not, and a
    /// private one's people.
    fn as_listed(&mut self, w: &Workspace, channel: ChannelId, private: bool, people: u32) {
        let kept = self
            .channels
            .get_mut(&w.id)
            .and_then(|s| s.channels.iter_mut().find(|(c, _)| c.id == channel));
        if let Some((c, _)) = kept {
            c.is_private = private;
            if private {
                c.member_count = people;
            }
        }
    }

    /// `access.fetch_channel_access`: for those who manage it or may mute
    /// there.
    pub(super) fn fetch_channel_access(
        &mut self,
        channel: ChannelId,
    ) -> Result<AccessReply, ApiError> {
        let (w, c) = self.visible_channel(channel)?;
        if !self.may_mute(&w, c.id) {
            return Err(forbidden(editor::NO_SEE_ACCESS));
        }
        Ok(AccessReply::ChannelAccess(self.list_of(&w, c.id)))
    }

    /// `access.mute_member` (for `span` ms), or `unmute_member` (`None`):
    /// the duration and reason first, then the channel (seen, may mute
    /// there), the person (a member, not the mock person or the owner,
    /// below them unless they own it). The person hears it, never the
    /// mock person.
    pub(super) fn mute_member(
        &mut self,
        channel: ChannelId,
        person: PersonId,
        span: Option<i64>,
        reason: &str,
    ) -> Result<AccessReply, ApiError> {
        let reason = crate::backend::access::reason(reason).map_err(invalid)?;
        let (w, c) = self.visible_channel(channel)?;
        if !self.may_mute(&w, c.id) {
            return Err(forbidden(editor::NO_MUTE));
        }
        if !self.in_ws(&w, person) {
            return Err(invalid(contract::NOT_THEIR_WORKSPACE));
        }
        if person == ME_ID || person == w.owner_id {
            return Err(forbidden(editor::MUTE_ABOVE));
        }
        if w.owner_id != ME_ID && self.position(&w, ME_ID) <= self.position(&w, person) {
            return Err(forbidden(editor::MUTE_ABOVE));
        }
        let mute = ChannelMute {
            workspace: w.id,
            channel: c.id,
            person,
            until_ms: span.map(|span| self.now_ms.saturating_add(span)),
            reason: if span.is_some() {
                reason.to_owned()
            } else {
                String::new()
            },
            set_by: Some(ME_ID),
        };
        self.access
            .mutes
            .retain(|m| !(m.channel == c.id && m.person == person));
        if mute.until_ms.is_some() {
            self.access.mutes.push(mute.clone());
        }
        Ok(AccessReply::Mute(mute))
    }
}
