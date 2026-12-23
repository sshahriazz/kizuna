//! Workspaces, invites, channels, categories and sessions, made and
//! checked as the server does.

use std::collections::HashMap;

use kizuna_contract_conversation::{self as conversation, Posters};

use super::messaging::new_id;
use super::{MockBackend, Structure};
use crate::backend::{
    ApiError, Category, CategoryId, Channel, ChannelKind, ChannelList, ChannelRef,
    ConversationReply, DirectoryReply, ErrorCode, Invite, MessageKind, Workspace,
    WorkspaceChannels, WorkspaceId, WorkspaceKind, WorkspaceVisibility,
};
use crate::mock::ME_ID;

impl MockBackend {
    /// A workspace made as the server would: the name checked the same
    /// way (before who may), owned by the mock person, with #general.
    pub(super) fn create_workspace(
        &mut self,
        name: &str,
        kind: WorkspaceKind,
    ) -> Result<DirectoryReply, ApiError> {
        let name = kizuna_contract_directory::workspace_name(name).map_err(invalid)?;
        if !self.policy.may_create {
            return Err(forbidden(kizuna_contract_directory::ADMINS_ONLY));
        }
        let now_ms = self.now_ms;
        let base =
            kizuna_contract_directory::slug_base(&name).unwrap_or_else(|| "workspace".into());
        let taken = |slug: &str| self.workspaces.iter().any(|w| w.slug == slug);
        let slug = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|s| !taken(s))
            .unwrap_or(base);
        let mut made = Workspace {
            id: new_id(&mut self.rng),
            slug,
            name,
            kind,
            owner_id: ME_ID,
            default_channel: None,
            member_count: 1,
            created_at_ms: now_ms,
            joined_at_ms: now_ms,
            visibility: WorkspaceVisibility::default_for(kind),
            about: crate::backend::WorkspaceAbout::default(),
        };
        let structure = Structure::template(&made, &mut self.rng);
        made.default_channel = structure.general();
        self.channels.insert(made.id, structure);
        self.workspaces.push(made.clone());
        Ok(DirectoryReply::WorkspaceCreated(made))
    }

    /// The workspace the mock person is in, or the server's refusal.
    pub(super) fn member_of(&self, workspace: WorkspaceId) -> Result<&Workspace, ApiError> {
        self.workspaces
            .iter()
            .find(|w| w.id == workspace)
            .ok_or_else(|| forbidden(conversation::NOT_A_MEMBER))
    }

    /// What the mock person sees of `workspace` (a member).
    pub(super) fn fetch_channels(
        &mut self,
        workspace: WorkspaceId,
    ) -> Result<ConversationReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        let admin = is_admin(&w);
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        let channel_list = ChannelList::default_for(w.kind);
        let mut list = WorkspaceChannels {
            workspace_id: w.id,
            categories: structure.categories.clone(),
            // A team lists the channels joined (5.2); a community every one,
            // the hidden flagged.
            channels: structure
                .channels
                .iter()
                .filter(|(c, posters)| {
                    sees(admin, *posters) && (channel_list == ChannelList::All || c.joined)
                })
                .map(|(c, posters)| as_seen(&w, c, *posters))
                .collect(),
            channel_list,
            may_create_channels: may_create_channels(&w),
            may_create_categories: admin,
        };
        list.sort();
        Ok(ConversationReply::Channels(list))
    }

    /// A channel made as the server makes one (of any kind; private: the
    /// mock person's and its first people's), at the end of its
    /// category. Checked in the server's order: membership, permission,
    /// kind, private, name, topic, category, taken.
    pub(super) fn create_channel(
        &mut self,
        workspace: WorkspaceId,
        name: &str,
        kind: ChannelKind,
        category: Option<CategoryId>,
        private: Option<&[crate::backend::PersonId]>,
        topic: &str,
    ) -> Result<ConversationReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        if !may_create_channels(&w) {
            return Err(forbidden(conversation::NO_CHANNELS));
        }
        // The kinds the server creates.
        if !conversation::CREATABLE_KINDS.contains(&kind.to_wire()) {
            return Err(invalid(conversation::KIND_NOT_YET));
        }
        let people = private
            .map(|named| self.first_people(&w, named))
            .transpose()?;
        let name = conversation::channel_name(name).map_err(invalid)?;
        let topic = topic.trim();
        if topic.chars().count() > conversation::TOPIC_MAX {
            return Err(invalid(crate::backend::channels::TOPIC_TOO_LONG));
        }
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        if let Some(id) = category
            && !structure.categories.iter().any(|c| c.id == id)
        {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                crate::backend::channels::NO_SUCH_CATEGORY,
            ));
        }
        if structure.channels.iter().any(|(c, _)| c.name == name) {
            return Err(invalid(&conversation::channel_taken(&name)));
        }
        let position = structure
            .channels
            .iter()
            .filter(|(c, _)| c.category_id == category)
            .map(|(c, _)| c.position + 1)
            .max()
            .unwrap_or(0);
        let made = Channel {
            id: new_id(&mut self.rng),
            workspace_id: w.id,
            kind,
            category_id: category,
            name,
            topic: topic.to_owned(),
            position,
            // A private channel's people: its maker and first people.
            member_count: people.as_ref().map_or(w.member_count, |p| p.count()),
            is_private: people.is_some(),
            created_by: Some(ME_ID),
            created_at_ms: self.now_ms,
            can_post: true,
            // As the server's reply says; the next fetch has the real one.
            can_mention_everyone: false,
            joined: true,
            hidden: false,
            slowmode_seconds: 0,
        };
        let posters = super::channels::first_posters(kind);
        structure.channels.push((made.clone(), posters));
        self.access.made(made.id, ME_ID, people);
        Ok(ConversationReply::ChannelCreated(made))
    }

    /// A category made as the server makes one (Admins), last.
    pub(super) fn create_category(
        &mut self,
        workspace: WorkspaceId,
        name: &str,
    ) -> Result<ConversationReply, ApiError> {
        let w = self.member_of(workspace)?.clone();
        if !is_admin(&w) {
            return Err(forbidden(conversation::NO_CATEGORIES));
        }
        let name = conversation::category_name(name).map_err(invalid)?;
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        let folded = name.to_lowercase();
        if structure
            .categories
            .iter()
            .any(|c| c.name.to_lowercase() == folded)
        {
            // In the asked words, as the server says it.
            return Err(invalid(&conversation::category_taken(&name)));
        }
        let made = Category {
            id: new_id(&mut self.rng),
            workspace_id: w.id,
            name,
            position: structure
                .categories
                .iter()
                .map(|c| c.position + 1)
                .max()
                .unwrap_or(0),
        };
        structure.categories.push(made.clone());
        Ok(ConversationReply::CategoryCreated(made))
    }

    /// An invite to one of the mock person's workspaces, as the server
    /// makes one (only the offered choices).
    pub(super) fn create_invite(
        &mut self,
        workspace: WorkspaceId,
        expires_in_s: u32,
        max_uses: u32,
    ) -> Result<DirectoryReply, ApiError> {
        use kizuna_contract_directory::invites::{EXPIRY_CHOICES, MAX_USES_CHOICES, code_from};
        // The choices first, as the server checks them.
        if !EXPIRY_CHOICES.contains(&expires_in_s) || !MAX_USES_CHOICES.contains(&max_uses) {
            return Err(invalid(
                "Choose how long the invite lasts and how many can use it from the lists.",
            ));
        }
        let Some(w) = self.workspaces.iter().find(|w| w.id == workspace).cloned() else {
            return Err(forbidden(kizuna_contract_directory::NO_INVITES));
        };
        let now = self.now_ms;
        let made = Invite {
            code: code_from(self.rng.u64(..).to_le_bytes()),
            workspace_id: w.id,
            created_by: ME_ID,
            created_by_name: crate::mock::name_of(crate::mock::ME).to_owned(),
            uses: 0,
            max_uses: (max_uses > 0).then_some(max_uses),
            expires_at_ms: (expires_in_s > 0).then(|| now + i64::from(expires_in_s) * 1000),
            created_at_ms: now,
            revoked: false,
        };
        self.invites.push((made.clone(), w));
        Ok(DirectoryReply::Invite(made))
    }

    pub(super) fn revoke_invite(
        &mut self,
        workspace: WorkspaceId,
        code: &str,
    ) -> Result<DirectoryReply, ApiError> {
        let code = canonical(code)?;
        let (i, _) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code && i.workspace_id == workspace)
            .ok_or_else(unknown_invite)?;
        i.revoked = true;
        Ok(DirectoryReply::Invite(i.clone()))
    }

    /// Joins as the server does: in already is fine; otherwise the invite
    /// must still work, and its use is counted.
    pub(super) fn accept_invite(&mut self, code: &str) -> Result<DirectoryReply, ApiError> {
        let code = canonical(code)?;
        // A personal invite to the mock person is a code like any other.
        if let Some(joined) = self.accept_personal(&code) {
            return Ok(joined);
        }
        let (invite, workspace) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code)
            .ok_or_else(unknown_invite)?;
        if let Some(w) = self.workspaces.iter().find(|w| w.id == workspace.id) {
            return Ok(DirectoryReply::Joined(w.clone()));
        }
        if let Some(problem) = usable(invite, self.now_ms) {
            return Err(invalid(&problem.message(&invite.created_by_name)));
        }
        invite.uses += 1;
        workspace.member_count += 1;
        let mut joined = workspace.clone();
        joined.joined_at_ms = self.now_ms;
        self.workspaces.push(joined.clone());
        self.access.joined(&joined);
        // The server writes "joined #general": that channel moves on. The
        // joiner subscribes to it only once it shows, so hears nothing.
        let general = structure_of(&mut self.channels, &mut self.rng, &joined).general();
        if let Some(general) = general {
            self.write(general.id, ME_ID, MessageKind::Joined);
        }
        Ok(DirectoryReply::Joined(joined))
    }

    /// Tests: an invite to someone else's `workspace` (one the mock person
    /// isn't in), so joining can be tried.
    /// It gets its kind's template (keeping its #general's id, if it has
    /// one), as the server made it.
    pub fn add_invite_to(&mut self, workspace: Workspace, invite: Invite) {
        structure_of(&mut self.channels, &mut self.rng, &workspace);
        self.invites.push((invite, workspace));
    }

    /// The mock person's sessions still signed in, their "last active"
    /// times counted back from the mock's wall time.
    pub(super) fn sessions(&self) -> Vec<crate::backend::DeviceSession> {
        crate::mock::device_sessions(self.now_ms)
            .into_iter()
            .filter(|s| !self.revoked.contains(&s.id))
            .collect()
    }
}

/// The structure of `w` in `channels`, made from its template (ids from
/// `rng`) the first time. A function of the two fields, not of the whole
/// mock, so ids can be drawn while the structure is borrowed.
pub(super) fn structure_of<'a>(
    channels: &'a mut HashMap<WorkspaceId, Structure>,
    rng: &mut fastrand::Rng,
    w: &Workspace,
) -> &'a mut Structure {
    channels
        .entry(w.id)
        .or_insert_with(|| Structure::template(w, rng))
}

/// `code` as the server keeps it, or its refusal (`INVALID`, why).
pub(super) fn canonical(code: &str) -> Result<String, ApiError> {
    use kizuna_contract_directory::invites::{Parsed, parse};
    match parse(code) {
        Parsed::Code(c) => Ok(c),
        Parsed::Incomplete(why) | Parsed::Wrong(why) => Err(invalid(why)),
    }
}

/// The server's `FORBIDDEN`, in its words.
pub(super) fn forbidden(why: &str) -> ApiError {
    ApiError::new(ErrorCode::Forbidden, why)
}

/// The server's `INVALID`, in its words.
pub(super) fn invalid(why: &str) -> ApiError {
    ApiError::new(ErrorCode::Invalid, why)
}

/// The server's `NOT_FOUND` for an invite code it doesn't have.
fn unknown_invite() -> ApiError {
    ApiError::new(
        ErrorCode::NotFound,
        kizuna_contract_directory::invites::UNKNOWN,
    )
}

/// Why `invite` can't be used at `now_ms`, if it can't.
pub(super) fn usable(
    invite: &Invite,
    now_ms: i64,
) -> Option<kizuna_contract_directory::invites::Problem> {
    use kizuna_contract_directory::invites::Problem;
    if invite.revoked {
        Some(Problem::Revoked)
    } else if invite.expires_at_ms.is_some_and(|e| e <= now_ms) {
        Some(Problem::Expired)
    } else if invite.max_uses.is_some_and(|m| invite.uses >= m) {
        Some(Problem::UsedUp)
    } else {
        None
    }
}

/// The mock person is an Admin of `w` (its owner); otherwise a member with
/// the base role.
pub(super) fn is_admin(w: &Workspace) -> bool {
    w.owner_id == ME_ID
}

/// Whether someone sees a channel whose posters are `posters`: a
/// community's #moderators only Admins (and moderators) see.
pub(super) fn sees(admin: bool, posters: Posters) -> bool {
    admin || posters != Posters::ModeratorsOnly
}

/// Whether someone may post in a channel whose posters are `posters`.
pub(super) fn may_post(admin: bool, posters: Posters) -> bool {
    admin || posters == Posters::Everyone
}

/// Who holds `create_channels`: Admins; in a team, every member too.
fn may_create_channels(w: &Workspace) -> bool {
    is_admin(w) || w.kind == WorkspaceKind::Team
}

/// `c` of `w` as the mock person sees it: how many can see it, and what
/// they may do there (an Admin posts and mentions everyone everywhere).
pub(super) fn as_seen(w: &Workspace, c: &Channel, posters: Posters) -> Channel {
    let admin = is_admin(w);
    Channel {
        // A private channel counts its own members; the others, everyone.
        member_count: if c.is_private {
            c.member_count
        } else {
            w.member_count
        },
        can_post: may_post(admin, posters) || c.created_by == Some(ME_ID),
        can_mention_everyone: admin,
        // Only a list of joined channels (a team's) says joined; a
        // community's says none is (as the server's: C32).
        joined: c.joined && ChannelList::default_for(w.kind) == ChannelList::Joined,
        ..c.clone()
    }
}

impl Structure {
    /// `w`'s kind's template, made by its owner when it was made; its
    /// #general keeps the id the workspace already names; the others' ids
    /// come from `rng`.
    fn template(w: &Workspace, rng: &mut fastrand::Rng) -> Self {
        let channel = |rng: &mut fastrand::Rng,
                       name: &str,
                       category: Option<CategoryId>,
                       position: i32| Channel {
            id: match &w.default_channel {
                Some(general) if general.name == name => general.id,
                _ => new_id(rng),
            },
            workspace_id: w.id,
            kind: ChannelKind::Text,
            category_id: category,
            name: name.to_owned(),
            topic: String::new(),
            position,
            member_count: w.member_count,
            is_private: false,
            created_by: Some(w.owner_id),
            created_at_ms: w.created_at_ms,
            can_post: true,
            can_mention_everyone: false,
            joined: true,
            hidden: false,
            slowmode_seconds: 0,
        };
        let mut categories = Vec::new();
        let mut channels = Vec::new();
        match w.kind {
            WorkspaceKind::Team => {
                for (position, (name, posters)) in (0..).zip(conversation::TEAM_CHANNELS) {
                    channels.push((channel(rng, name, None, position), posters));
                }
            }
            WorkspaceKind::Community => {
                for (position, (name, inside)) in (0..).zip(conversation::COMMUNITY_CATEGORIES) {
                    let category = Category {
                        id: new_id(rng),
                        workspace_id: w.id,
                        name: name.to_owned(),
                        position,
                    };
                    for (at, (name, posters)) in (0..).zip(inside) {
                        channels.push((channel(rng, name, Some(category.id), at), *posters));
                    }
                    categories.push(category);
                }
                // Its moderators' private channel, at the end of its
                // category (5.2), with no members of its own: Admins
                // and moderators see it by their role.
                let (inside, (name, posters)) = conversation::COMMUNITY_PRIVATE;
                if let Some(category) = categories.iter().find(|c| c.name == inside) {
                    let at = channels
                        .iter()
                        .filter(|(c, _)| c.category_id == Some(category.id))
                        .count();
                    let mut private = channel(
                        rng,
                        name,
                        Some(category.id),
                        i32::try_from(at).unwrap_or(i32::MAX),
                    );
                    private.is_private = true;
                    private.member_count = 0;
                    channels.push((private, posters));
                }
            }
        }
        Self {
            categories,
            channels,
        }
    }

    /// Where the workspace opens: its #general.
    pub(super) fn general(&self) -> Option<ChannelRef> {
        self.channels
            .iter()
            .find(|(c, _)| c.name == conversation::GENERAL)
            .map(|(c, _)| ChannelRef {
                id: c.id,
                name: c.name.clone(),
            })
    }
}
