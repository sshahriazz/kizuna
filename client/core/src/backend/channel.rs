//! Channels and categories, and how a workspace's sidebar lists them.

use super::WorkspaceKind;

/// What a channel is for. Only [`ChannelKind::is_offered`] kinds can be
/// created now (5.1: text); the others show as "Coming soon" (announcement
/// 10.4, forum 9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum ChannelKind {
    #[default]
    Text,
    Announcement,
    Forum,
}

impl ChannelKind {
    /// Every kind, in the order the create dialog lists them.
    pub const ALL: [Self; 3] = [Self::Text, Self::Announcement, Self::Forum];

    /// "Text", "Announcement", "Forum".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Announcement => "Announcement",
            Self::Forum => "Forum",
        }
    }

    /// The server creates channels of this kind now (the contract's
    /// `OFFERED_KINDS`); otherwise "Coming soon".
    #[must_use]
    pub fn is_offered(self) -> bool {
        kizuna_contract_conversation::OFFERED_KINDS.contains(&self.to_wire())
    }

    /// The contract's kind (what the wire carries).
    #[must_use]
    pub fn to_wire(self) -> kizuna_contract_conversation::ChannelKind {
        use kizuna_contract_conversation::ChannelKind as Wire;
        match self {
            Self::Text => Wire::Text,
            Self::Announcement => Wire::Announcement,
            Self::Forum => Wire::Forum,
        }
    }

    /// From the wire; unspecified is text.
    #[must_use]
    pub fn from_wire(kind: kizuna_contract_conversation::ChannelKind) -> Self {
        use kizuna_contract_conversation::ChannelKind as Wire;
        match kind {
            Wire::Announcement => Self::Announcement,
            Wire::Forum => Self::Forum,
            Wire::Text | Wire::Unspecified => Self::Text,
        }
    }
}

/// How a workspace's sidebar lists channels (a workspace setting whose
/// starting value follows its kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelList {
    /// A team's: the channels the person joined. Joining arrives with 5.2;
    /// until then every channel they can see, as [`ChannelList::All`].
    #[default]
    Joined,
    /// A community's: every channel the person can see, in categories.
    All,
}

impl ChannelList {
    /// Where a new workspace of `kind` starts.
    #[must_use]
    pub fn default_for(kind: WorkspaceKind) -> Self {
        match kind {
            WorkspaceKind::Team => Self::Joined,
            WorkspaceKind::Community => Self::All,
        }
    }
}

/// A shared, ordered group of channels in a workspace, made by Admins. It
/// carries no permissions; collapsing one is personal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    /// A UUID.
    pub id: String,
    /// A UUID.
    pub workspace_id: String,
    /// 1 to 50 characters, unique in the workspace (case-insensitive).
    pub name: String,
    /// Ascending; ties by id.
    pub position: i32,
}

/// A channel the person can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// A UUID.
    pub id: String,
    /// A UUID.
    pub workspace_id: String,
    pub kind: ChannelKind,
    /// Its category's id; `None`: uncategorised (listed before the
    /// categories).
    pub category_id: Option<String>,
    /// Lowercase letters, digits and hyphens ("general"; shown as
    /// "#general").
    pub name: String,
    /// May be empty.
    pub topic: String,
    /// Ascending within its category; ties by id.
    pub position: i32,
    /// How many members can see it (the server counts; never the client).
    pub member_count: u32,
    /// Its access list keeps the base role out (private channels: 5.2).
    pub is_private: bool,
    /// Who made it (a UUID); `None` when the server didn't say.
    pub created_by: Option<String>,
    /// Unix milliseconds.
    pub created_at_ms: i64,
    /// Whether the person may post in it (#rules: Admins; #announcements:
    /// Moderators and Admins). A pushed channel carries the answer for the
    /// base role; a fetch gives the person's own.
    pub can_post: bool,
}

/// A workspace's channels the person can see and its categories, in the
/// order the sidebar lists them: categories by position; channels
/// uncategorised first, then by their category's position, then their own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceChannels {
    /// A UUID.
    pub workspace_id: String,
    /// In order.
    pub categories: Vec<Category>,
    /// In order (see [`WorkspaceChannels::sort`]).
    pub channels: Vec<Channel>,
    /// How the sidebar lists them.
    pub channel_list: ChannelList,
    /// The person may create channels here (otherwise the create dialog
    /// says [`channels::NO_CHANNELS`](super::channels::NO_CHANNELS)).
    pub may_create_channels: bool,
    /// The person may create categories here (otherwise
    /// [`channels::NO_CATEGORIES`](super::channels::NO_CATEGORIES)).
    pub may_create_categories: bool,
}

impl WorkspaceChannels {
    /// One channel by id.
    #[must_use]
    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == id)
    }

    /// One channel by name ("general").
    #[must_use]
    pub fn channel_named(&self, name: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.name == name)
    }

    /// One category by id.
    #[must_use]
    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// The sidebar's groups, in order: the uncategorised channels (`None`;
    /// only when there are any, and with any whose category isn't known
    /// here), then every category with its channels (empty ones too).
    #[must_use]
    pub fn sections(&self) -> Vec<(Option<&Category>, Vec<&Channel>)> {
        let loose: Vec<&Channel> = self.channels.iter().filter(|c| self.rank(c) == 0).collect();
        let mut out = Vec::with_capacity(self.categories.len() + 1);
        if !loose.is_empty() {
            out.push((None, loose));
        }
        for category in &self.categories {
            let inside = self
                .channels
                .iter()
                .filter(|c| c.category_id.as_deref() == Some(category.id.as_str()))
                .collect();
            out.push((Some(category), inside));
        }
        out
    }

    /// Adds `channel`, or updates it if it is here already; keeps the
    /// order. False if nothing changed (or it belongs to another
    /// workspace).
    pub fn add_channel(&mut self, channel: &Channel) -> bool {
        if channel.workspace_id != self.workspace_id {
            return false;
        }
        match self.channels.iter_mut().find(|c| c.id == channel.id) {
            Some(have) if have == channel => return false,
            Some(have) => have.clone_from(channel),
            None => self.channels.push(channel.clone()),
        }
        self.sort();
        true
    }

    /// Adds `category`, or updates it if it is here already; keeps the
    /// order. False if nothing changed (or it belongs to another
    /// workspace).
    pub fn add_category(&mut self, category: &Category) -> bool {
        if category.workspace_id != self.workspace_id {
            return false;
        }
        match self.categories.iter_mut().find(|c| c.id == category.id) {
            Some(have) if have == category => return false,
            Some(have) => have.clone_from(category),
            None => self.categories.push(category.clone()),
        }
        self.sort();
        true
    }

    /// Puts categories and channels in the sidebar's order (see the type).
    pub fn sort(&mut self) {
        self.categories
            .sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
        let mut channels = std::mem::take(&mut self.channels);
        channels.sort_by(|a, b| {
            (self.rank(a), a.position, &a.id).cmp(&(self.rank(b), b.position, &b.id))
        });
        self.channels = channels;
    }

    /// 0 for uncategorised (or an unknown category), else 1 + the
    /// category's place.
    fn rank(&self, channel: &Channel) -> usize {
        channel
            .category_id
            .as_deref()
            .and_then(|id| self.categories.iter().position(|c| c.id == id))
            .map_or(0, |i| i + 1)
    }
}
