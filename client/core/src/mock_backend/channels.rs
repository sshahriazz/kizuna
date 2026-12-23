//! A channel's settings (slice 5.3), joining, leaving and hiding (5.2),
//! its details (5.4), the channels two people share (3.4) and the
//! switcher's search (12.1), as the server answers them (C21). The mock
//! person manages every channel of a workspace they own, and none
//! elsewhere; nobody hears their own change (the server pushes to their
//! other sessions, which the mock has none of).

use kizuna_contract_conversation::{self as conversation, Posters, joining, search, settings};

use super::directory::{as_seen, forbidden, invalid, is_admin, sees, structure_of};
use super::{MockBackend, Structure};
use crate::backend::{
    ApiError, Channel, ChannelChange, ChannelDetails, ChannelGone, ChannelId, ChannelKind,
    ChannelList, ChannelUpdate, ConversationReply, ErrorCode, MessageKind, PersonId, PlacedChannel,
    Workspace, WorkspaceId,
};
use crate::mock::{ME, ME_ID, name_of};

/// The server's `NOT_FOUND` for a channel that isn't there (or can't be
/// seen: one answer).
fn no_channel() -> ApiError {
    ApiError::new(ErrorCode::NotFound, joining::NO_SUCH_CHANNEL)
}

/// Who posts in a new channel of `kind` besides its maker: in an
/// announcement channel, Moderators and Admins.
pub(super) fn first_posters(kind: ChannelKind) -> Posters {
    match kind {
        ChannelKind::Announcement => Posters::Moderators,
        _ => Posters::Everyone,
    }
}

impl MockBackend {
    /// The workspace of `channel` (one the mock person can see), and its
    /// place in the workspace's structure.
    fn locate(&self, channel: ChannelId) -> Result<(Workspace, usize), ApiError> {
        self.workspaces
            .iter()
            .find_map(|w| {
                let admin = is_admin(w);
                let at = self
                    .channels
                    .get(&w.id)?
                    .channels
                    .iter()
                    .position(|(c, posters)| c.id == channel && sees(admin, *posters))?;
                Some((w.clone(), at))
            })
            .ok_or_else(no_channel)
    }

    /// `w`'s structure (it exists: [`Self::locate`] found it there).
    fn structure(&mut self, w: &Workspace) -> &mut Structure {
        structure_of(&mut self.channels, &mut self.rng, w)
    }

    /// `channel` as the mock person sees it now.
    fn seen(&mut self, w: &Workspace, at: usize) -> Result<Channel, ApiError> {
        let (c, posters) = self.structure(w).channels.get(at).ok_or_else(no_channel)?;
        Ok(as_seen(w, c, *posters))
    }

    /// `conversation.update_channel`, checked in the server's order.
    pub(super) fn update_channel(
        &mut self,
        change: &ChannelChange,
    ) -> Result<ConversationReply, ApiError> {
        let (w, at) = self.locate(change.channel)?;
        let admin = is_admin(&w);
        if (change.name.is_some() || change.topic.is_some()) && !admin {
            return Err(forbidden(settings::NO_MANAGE));
        }
        if change.place.is_some() && !admin {
            return Err(forbidden(settings::NO_ARRANGE));
        }
        if change.slowmode_seconds.is_some() && !admin {
            return Err(forbidden(settings::NO_SLOWMODE));
        }
        change.check().map_err(invalid)?;
        let structure = self.structure(&w);
        if let Some(category) = change.place.and_then(|p| p.category)
            && !structure.categories.iter().any(|c| c.id == category)
        {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                conversation::NO_SUCH_CATEGORY,
            ));
        }
        let name = change
            .name
            .as_deref()
            .map(conversation::channel_name)
            .transpose()
            .map_err(invalid)?;
        if let Some(name) = &name
            && structure
                .channels
                .iter()
                .any(|(c, _)| c.name == *name && c.id != change.channel)
        {
            return Err(invalid(&conversation::channel_taken(name)));
        }
        let before: Vec<PlacedChannel> = structure.channels.iter().map(placed).collect();
        let (c, _) = structure.channels.get_mut(at).ok_or_else(no_channel)?;
        let was = (c.name.clone(), c.topic.clone(), c.slowmode_seconds);
        if let Some(name) = name {
            c.name = name;
        }
        if let Some(topic) = &change.topic {
            topic.trim().clone_into(&mut c.topic);
        }
        if let Some(seconds) = change.slowmode_seconds {
            c.slowmode_seconds = seconds;
        }
        let (name, topic, slowmode_seconds) = (c.name.clone(), c.topic.clone(), c.slowmode_seconds);
        if let Some(place) = change.place {
            structure.place(change.channel, place.category, place.position);
        }
        let places = structure
            .channels
            .iter()
            .map(placed)
            .filter(|p| !before.contains(p))
            .collect();
        let now = (name.as_str(), topic.as_str(), slowmode_seconds);
        self.log_channel_change(w.id, change.channel, (&was.0, &was.1, was.2), now);
        Ok(ConversationReply::ChannelUpdated(ChannelUpdate {
            workspace: w.id,
            channel: change.channel,
            name,
            topic,
            places,
            slowmode_seconds,
        }))
    }

    /// `conversation.archive_channel`: off every list (its messages kept).
    pub(super) fn archive_channel(
        &mut self,
        channel: ChannelId,
    ) -> Result<ConversationReply, ApiError> {
        let (w, at) = self.locate(channel)?;
        if !is_admin(&w) {
            return Err(forbidden(settings::NO_MANAGE));
        }
        if w.default_channel.as_ref().is_some_and(|d| d.id == channel) {
            return Err(invalid(settings::DEFAULT_CANT_ARCHIVE));
        }
        self.structure(&w).channels.remove(at);
        self.subscribed.retain(|c| *c != channel);
        Ok(ConversationReply::ChannelArchived(ChannelGone {
            workspace: w.id,
            channel,
        }))
    }

    /// `conversation.browse_channels`: every channel the mock person can
    /// see, joined or not, by name.
    pub(super) fn browse_channels(
        &mut self,
        workspace: WorkspaceId,
        query: &str,
    ) -> Result<ConversationReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        let admin = is_admin(&w);
        let query = crate::backend::conversation::browse_query(query)
            .map_err(invalid)?
            .to_lowercase();
        let mut channels: Vec<Channel> = self
            .structure(&w)
            .channels
            .iter()
            .filter(|(c, posters)| sees(admin, *posters) && c.name.contains(&query))
            .map(|(c, posters)| as_seen(&w, c, *posters))
            .collect();
        channels.sort_by(|a, b| a.name.cmp(&b.name));
        channels.truncate(joining::BROWSE_MAX);
        Ok(ConversationReply::Browsed {
            workspace,
            channels,
        })
    }

    /// `conversation.join_channel`, `leave_channel` and `hide_channel`:
    /// the sidebar's own rules (`joined`: `Some` to join or leave).
    pub(super) fn membership(
        &mut self,
        channel: ChannelId,
        joined: Option<bool>,
        hidden: Option<bool>,
    ) -> Result<ConversationReply, ApiError> {
        let (w, at) = self.locate(channel)?;
        let all = ChannelList::default_for(w.kind) == ChannelList::All;
        let default = w.default_channel.as_ref().is_some_and(|d| d.id == channel);
        if joined.is_some() && all {
            return Err(invalid(joining::EVERY_CHANNEL_LISTED));
        }
        if hidden.is_some() && !all {
            return Err(invalid(joining::LEAVE_INSTEAD));
        }
        if default && (joined == Some(false) || hidden == Some(true)) {
            return Err(invalid(joining::DEFAULT_STAYS));
        }
        let (c, _) = self
            .structure(&w)
            .channels
            .get_mut(at)
            .ok_or_else(no_channel)?;
        let newly = joined == Some(true) && !c.joined;
        if let Some(joined) = joined {
            c.joined = joined;
        }
        if let Some(hidden) = hidden {
            c.hidden = hidden;
        }
        if newly {
            // Joining posts "joined" in the channel.
            self.write(channel, ME_ID, MessageKind::Joined);
        }
        Ok(ConversationReply::Membership(self.seen(&w, at)?))
    }

    /// `conversation.fetch_channel_details`: who made it and who is in it
    /// (a workspace's members are the mock people its count says).
    pub(super) fn channel_details(
        &mut self,
        channel: ChannelId,
    ) -> Result<ConversationReply, ApiError> {
        let (w, at) = self.locate(channel)?;
        let seen = self.seen(&w, at)?;
        // As the server: a private channel lists its own people (one the
        // mock person made: them; a #moderators: nobody of its own).
        let everyone = !seen.is_private
            && (ChannelList::default_for(w.kind) == ChannelList::All
                || w.default_channel.as_ref().is_some_and(|d| d.id == channel));
        let members = if everyone {
            Vec::new()
        } else if seen.is_private {
            self.access.people_in(channel)
        } else {
            self.member_ids(&w)
        };
        let created_by_name = match seen.created_by {
            Some(p) if p == ME_ID => name_of(ME).to_owned(),
            Some(p) => crate::mock::person_with_id(p)
                .map(|m| m.name.to_owned())
                .unwrap_or_default(),
            None => String::new(),
        };
        Ok(ConversationReply::Details(Box::new(ChannelDetails {
            channel: seen,
            created_by_name,
            can_manage: is_admin(&w),
            everyone,
            members,
            next_post_at_ms: None,
        })))
    }

    /// `conversation.fetch_common_channels`: the channels of `workspace`
    /// both can see, when `person` is a member too (the other mock people
    /// are base members: they see no private channel); asked about
    /// themself, every one the mock person sees.
    pub(super) fn common_channels(
        &mut self,
        workspace: WorkspaceId,
        person: PersonId,
    ) -> Result<ConversationReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        if !self.member_ids(&w).contains(&person) {
            return Ok(ConversationReply::CommonChannels(Vec::new()));
        }
        let admin = is_admin(&w);
        let structure = self.structure(&w);
        // In the sidebar's order.
        let mut list = crate::backend::WorkspaceChannels {
            workspace_id: w.id,
            categories: structure.categories.clone(),
            channels: structure
                .channels
                .iter()
                .filter(|(c, posters)| sees(admin, *posters) && (person == ME_ID || !c.is_private))
                .map(|(c, _)| c.clone())
                .collect(),
            channel_list: ChannelList::default_for(w.kind),
            may_create_channels: false,
            may_create_categories: false,
        };
        list.sort();
        Ok(ConversationReply::CommonChannels(
            list.channels.iter().map(|c| c.id).collect(),
        ))
    }

    /// `conversation.search_channels`: ranked as the contract ranks.
    pub(super) fn search_channels(
        &mut self,
        query: &str,
        workspace: Option<WorkspaceId>,
        limit: u32,
    ) -> Result<ConversationReply, ApiError> {
        let query = search::query(query).map_err(invalid)?;
        let spaces: Vec<Workspace> = match workspace {
            Some(id) => vec![self.member_of(id)?.clone()],
            None => self.workspaces.clone(),
        };
        let mut found: Vec<(u8, Channel)> = Vec::new();
        for w in &spaces {
            let admin = is_admin(w);
            for (c, posters) in &self.structure(w).channels {
                if !sees(admin, *posters) {
                    continue;
                }
                if let Some(rank) = search::rank(&c.name, &c.topic, &query) {
                    found.push((rank, as_seen(w, c, *posters)));
                }
            }
        }
        found.sort_by(|(ra, a), (rb, b)| {
            (ra, a.name.len(), &a.name).cmp(&(rb, b.name.len(), &b.name))
        });
        let limit = match limit {
            0 => search::SEARCH_LIMIT_DEFAULT,
            n => n.min(search::SEARCH_LIMIT_MAX),
        };
        found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(ConversationReply::ChannelMatches(
            found.into_iter().map(|(_, c)| c).collect(),
        ))
    }
}

/// Where `(c, _)` is.
fn placed((c, _): &(Channel, kizuna_contract_conversation::Posters)) -> PlacedChannel {
    PlacedChannel {
        channel: c.id,
        category: c.category_id,
        position: c.position,
    }
}

impl Structure {
    /// Moves `channel` to `position` (past the end: last) of `category`,
    /// and numbers both groups again from 0, as the server does.
    fn place(
        &mut self,
        channel: ChannelId,
        category: Option<crate::backend::CategoryId>,
        position: u32,
    ) {
        let Some(at) = self.channels.iter().position(|(c, _)| c.id == channel) else {
            return;
        };
        let from = self.channels.get(at).and_then(|(c, _)| c.category_id);
        let group = |of: Option<crate::backend::CategoryId>| {
            let mut ids: Vec<(i32, ChannelId)> = self
                .channels
                .iter()
                .filter(|(c, _)| c.category_id == of && c.id != channel)
                .map(|(c, _)| (c.position, c.id))
                .collect();
            ids.sort();
            ids.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
        };
        let old = group(from);
        let mut new = group(category);
        let at = usize::try_from(position)
            .unwrap_or(usize::MAX)
            .min(new.len());
        new.insert(at, channel);
        for (ids, of) in [(old, from), (new, category)] {
            for (i, id) in (0..).zip(ids) {
                if let Some((c, _)) = self.channels.iter_mut().find(|(c, _)| c.id == id) {
                    c.category_id = of;
                    c.position = i;
                }
            }
        }
    }
}
