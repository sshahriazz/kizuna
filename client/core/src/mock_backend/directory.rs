//! Workspaces, invites, channels, categories and sessions, made and
//! checked as the server does.

use std::collections::HashMap;

use kizuna_contract_conversation::{self as conversation, Posters};

use super::messaging::uuid;
use super::{MockBackend, Structure};
use crate::backend::{
    BackendError, Category, Channel, ChannelKind, ChannelList, ChannelRef, Invite, MessageKind,
    Reply, Workspace, WorkspaceChannels, WorkspaceKind, WorkspaceVisibility,
};

impl MockBackend {
    /// A workspace made as the server would: the name checked the same
    /// way, owned by the mock person, with #general.
    pub(super) fn create_workspace(
        &mut self,
        name: &str,
        kind: WorkspaceKind,
    ) -> Result<Reply, BackendError> {
        if !self.policy.may_create {
            return Err(BackendError::Server(
                kizuna_contract_directory::ADMINS_ONLY.to_owned(),
            ));
        }
        let name = kizuna_contract_directory::workspace_name(name)
            .map_err(|why| BackendError::Server(why.to_owned()))?;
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
            id: self.next_uuid(),
            slug,
            name,
            kind,
            owner_id: crate::mock::ME.to_owned(),
            default_channel: None,
            member_count: 1,
            created_at_ms: now_ms,
            joined_at_ms: now_ms,
            visibility: WorkspaceVisibility::default_for(kind),
        };
        let structure = Structure::template(&made, &mut self.rng);
        made.default_channel = structure.general();
        self.channels.insert(made.id.clone(), structure);
        self.workspaces.push(made.clone());
        Ok(Reply::WorkspaceCreated(made))
    }

    /// The workspace the mock person is in, or the server's refusal.
    fn member_of(&self, workspace: &str) -> Result<&Workspace, BackendError> {
        self.workspaces
            .iter()
            .find(|w| w.id == workspace)
            .ok_or_else(|| BackendError::Server(conversation::NOT_A_MEMBER.to_owned()))
    }

    /// What the mock person sees of `workspace` (a member).
    pub(super) fn fetch_channels(&mut self, workspace: &str) -> Result<Reply, BackendError> {
        let w = self.member_of(workspace)?.clone();
        let admin = is_admin(&w);
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        let mut list = WorkspaceChannels {
            workspace_id: w.id.clone(),
            categories: structure.categories.clone(),
            channels: structure
                .channels
                .iter()
                .map(|(c, posters)| Channel {
                    member_count: w.member_count,
                    can_post: admin || *posters == Posters::Everyone,
                    ..c.clone()
                })
                .collect(),
            channel_list: ChannelList::default_for(w.kind),
            may_create_channels: may_create_channels(&w),
            may_create_categories: admin,
        };
        list.sort();
        Ok(Reply::Channels(list))
    }

    /// A text channel made as the server makes one, at the end of its
    /// category.
    pub(super) fn create_channel(
        &mut self,
        workspace: &str,
        name: &str,
        kind: ChannelKind,
        category: Option<&str>,
        private: bool,
        topic: &str,
    ) -> Result<Reply, BackendError> {
        let refuse = |why: &str| Err(BackendError::Server(why.to_owned()));
        let w = self.member_of(workspace)?.clone();
        if !may_create_channels(&w) {
            return refuse(conversation::NO_CHANNELS);
        }
        if !kind.is_offered() {
            return refuse(conversation::KIND_NOT_YET);
        }
        if private {
            return refuse(conversation::NO_PRIVATE_YET);
        }
        let name =
            conversation::channel_name(name).map_err(|why| BackendError::Server(why.to_owned()))?;
        if topic.chars().count() > conversation::TOPIC_MAX {
            return refuse(crate::backend::channels::TOPIC_TOO_LONG);
        }
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        let category = category.filter(|c| !c.is_empty());
        if let Some(id) = category
            && !structure.categories.iter().any(|c| c.id == id)
        {
            return refuse(crate::backend::channels::NO_SUCH_CATEGORY);
        }
        if structure.channels.iter().any(|(c, _)| c.name == name) {
            return refuse(&conversation::channel_taken(&name));
        }
        let position = structure
            .channels
            .iter()
            .filter(|(c, _)| c.category_id.as_deref() == category)
            .map(|(c, _)| c.position + 1)
            .max()
            .unwrap_or(0);
        let made = Channel {
            id: uuid(&mut self.rng),
            workspace_id: w.id.clone(),
            kind,
            category_id: category.map(str::to_owned),
            name,
            topic: topic.trim().to_owned(),
            position,
            member_count: w.member_count,
            is_private: false,
            created_by: Some(crate::mock::ME.to_owned()),
            created_at_ms: self.now_ms,
            can_post: true,
        };
        structure.channels.push((made.clone(), Posters::Everyone));
        Ok(Reply::ChannelCreated(made))
    }

    /// A category made as the server makes one (Admins), last.
    pub(super) fn create_category(
        &mut self,
        workspace: &str,
        name: &str,
    ) -> Result<Reply, BackendError> {
        let w = self.member_of(workspace)?.clone();
        if !is_admin(&w) {
            return Err(BackendError::Server(conversation::NO_CATEGORIES.to_owned()));
        }
        let name = conversation::category_name(name)
            .map_err(|why| BackendError::Server(why.to_owned()))?;
        let structure = structure_of(&mut self.channels, &mut self.rng, &w);
        let folded = name.to_lowercase();
        if let Some(have) = structure
            .categories
            .iter()
            .find(|c| c.name.to_lowercase() == folded)
        {
            return Err(BackendError::Server(conversation::category_taken(
                &have.name,
            )));
        }
        let made = Category {
            id: uuid(&mut self.rng),
            workspace_id: w.id.clone(),
            name,
            position: structure
                .categories
                .iter()
                .map(|c| c.position + 1)
                .max()
                .unwrap_or(0),
        };
        structure.categories.push(made.clone());
        Ok(Reply::CategoryCreated(made))
    }

    /// An invite to one of the mock person's workspaces, as the server
    /// makes one (only the offered choices).
    pub(super) fn create_invite(
        &mut self,
        workspace: &str,
        expires_in_s: u32,
        max_uses: u32,
    ) -> Result<Reply, BackendError> {
        use kizuna_contract_directory::invites::{EXPIRY_CHOICES, MAX_USES_CHOICES, code_from};
        let Some(w) = self.workspaces.iter().find(|w| w.id == workspace).cloned() else {
            return Err(BackendError::Server(
                kizuna_contract_directory::NO_INVITES.to_owned(),
            ));
        };
        if !EXPIRY_CHOICES.contains(&expires_in_s) || !MAX_USES_CHOICES.contains(&max_uses) {
            return Err(BackendError::Server(
                "Choose how long the invite lasts and how many can use it from the lists.".into(),
            ));
        }
        let now = self.now_ms;
        let made = Invite {
            code: code_from(self.rng.u64(..).to_le_bytes()),
            workspace_id: w.id.clone(),
            created_by: crate::mock::ME.to_owned(),
            created_by_name: crate::mock::person_by_id(crate::mock::ME).name.to_owned(),
            uses: 0,
            max_uses: (max_uses > 0).then_some(max_uses),
            expires_at_ms: (expires_in_s > 0).then(|| now + i64::from(expires_in_s) * 1000),
            created_at_ms: now,
            revoked: false,
        };
        self.invites.push((made.clone(), w));
        Ok(Reply::Invite(made))
    }

    pub(super) fn revoke_invite(
        &mut self,
        workspace: &str,
        code: &str,
    ) -> Result<Reply, BackendError> {
        let code = canonical(code)?;
        let (i, _) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code && i.workspace_id == workspace)
            .ok_or_else(|| {
                BackendError::Server(kizuna_contract_directory::invites::UNKNOWN.to_owned())
            })?;
        i.revoked = true;
        Ok(Reply::Invite(i.clone()))
    }

    /// Joins as the server does: in already is fine; otherwise the invite
    /// must still work, and its use is counted.
    pub(super) fn accept_invite(&mut self, code: &str) -> Result<Reply, BackendError> {
        let code = canonical(code)?;
        let (invite, workspace) = self
            .invites
            .iter_mut()
            .find(|(i, _)| i.code == code)
            .ok_or_else(|| {
                BackendError::Server(kizuna_contract_directory::invites::UNKNOWN.to_owned())
            })?;
        if let Some(w) = self.workspaces.iter().find(|w| w.id == workspace.id) {
            return Ok(Reply::Joined(w.clone()));
        }
        if let Some(problem) = usable(invite, self.now_ms) {
            return Err(BackendError::Server(
                problem.message(&invite.created_by_name),
            ));
        }
        invite.uses += 1;
        workspace.member_count += 1;
        let mut joined = workspace.clone();
        joined.joined_at_ms = self.now_ms;
        self.workspaces.push(joined.clone());
        // The server writes "joined #general": that channel moves on. The
        // joiner subscribes to it only once it shows, so hears nothing.
        let general = structure_of(&mut self.channels, &mut self.rng, &joined).general();
        if let Some(general) = general {
            self.write(&general.id, crate::mock::ME, MessageKind::Joined);
        }
        Ok(Reply::Joined(joined))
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
fn structure_of<'a>(
    channels: &'a mut HashMap<String, Structure>,
    rng: &mut fastrand::Rng,
    w: &Workspace,
) -> &'a mut Structure {
    channels
        .entry(w.id.clone())
        .or_insert_with(|| Structure::template(w, rng))
}

fn canonical(code: &str) -> Result<String, BackendError> {
    use kizuna_contract_directory::invites::{Parsed, parse};
    match parse(code) {
        Parsed::Code(c) => Ok(c),
        Parsed::Incomplete(why) | Parsed::Wrong(why) => Err(BackendError::Server(why.to_owned())),
    }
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
    w.owner_id == crate::mock::ME
}

/// Who holds `create_channels`: Admins; in a team, every member too.
fn may_create_channels(w: &Workspace) -> bool {
    is_admin(w) || w.kind == WorkspaceKind::Team
}

impl Structure {
    /// `w`'s kind's template, made by its owner when it was made; its
    /// #general keeps the id the workspace already names; the others' ids
    /// come from `rng`.
    fn template(w: &Workspace, rng: &mut fastrand::Rng) -> Self {
        let channel =
            |rng: &mut fastrand::Rng, name: &str, category: Option<&str>, position: i32| Channel {
                id: match &w.default_channel {
                    Some(general) if general.name == name => general.id.clone(),
                    _ => uuid(rng),
                },
                workspace_id: w.id.clone(),
                kind: ChannelKind::Text,
                category_id: category.map(str::to_owned),
                name: name.to_owned(),
                topic: String::new(),
                position,
                member_count: w.member_count,
                is_private: false,
                created_by: Some(w.owner_id.clone()),
                created_at_ms: w.created_at_ms,
                can_post: true,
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
                        id: uuid(rng),
                        workspace_id: w.id.clone(),
                        name: name.to_owned(),
                        position,
                    };
                    for (at, (name, posters)) in (0..).zip(inside) {
                        channels.push((channel(rng, name, Some(&category.id), at), *posters));
                    }
                    categories.push(category);
                }
            }
        }
        Self {
            categories,
            channels,
        }
    }

    /// Where the workspace opens: its #general.
    fn general(&self) -> Option<ChannelRef> {
        self.channels
            .iter()
            .find(|(c, _)| c.name == conversation::GENERAL)
            .map(|(c, _)| ChannelRef {
                id: c.id.clone(),
                name: c.name.clone(),
            })
    }
}
