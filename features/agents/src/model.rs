//! What the agents screens share: the catalogue, who is connected with
//! which grants, what agents did, what waits for a human, and the kill
//! switch. One entity ([`Agents`]); every screen observes it.
//!
//! The agents and their makers are invented; nothing here is a real
//! product or company.

use gpui::{Context, SharedString};
use kizuna_client_core::mock;

/// An agent people can connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInfo {
    pub name: SharedString,
    pub maker: SharedString,
    pub description: SharedString,
    /// Where it usually works (its consent screen suggests this channel).
    pub home: &'static str,
    /// Added by URL rather than from the catalogue.
    pub custom: bool,
}

/// The agents on offer: (name, maker, what it does, its usual channel).
pub const CATALOGUE: [(&str, &str, &str, &str); 3] = [
    (
        "Release assistant",
        "Lantern Works",
        "Drafts release notes from merged work and posts them once someone approves.",
        "deploys",
    ),
    (
        "Notes taker",
        "Quillfeather",
        "Turns long threads and calls into short notes with decisions and owners.",
        "design",
    ),
    (
        "Triage helper",
        "Harbour Tools",
        "Sorts new bug reports, adds labels and asks reporters for missing details.",
        "dev-ops",
    ),
];

/// Catalogue agent `ix`.
#[must_use]
pub fn catalogue(ix: usize) -> AgentInfo {
    let (name, maker, description, home) = CATALOGUE[ix];
    AgentInfo {
        name: name.into(),
        maker: maker.into(),
        description: description.into(),
        home,
        custom: false,
    }
}

/// What an agent may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    ReadMessages,
    PostMessages,
    AddReactions,
    ReadMembers,
    CreateThreads,
}

impl Scope {
    pub const ALL: [Self; 5] = [
        Self::ReadMessages,
        Self::PostMessages,
        Self::AddReactions,
        Self::ReadMembers,
        Self::CreateThreads,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::ReadMessages => "Read messages in chosen channels",
            Self::PostMessages => "Post messages",
            Self::AddReactions => "Add reactions",
            Self::ReadMembers => "Read the member list",
            Self::CreateThreads => "Create threads",
        }
    }

    /// What it means, in plain words.
    #[must_use]
    pub fn explanation(self) -> &'static str {
        match self {
            Self::ReadMessages => {
                "It sees messages in the channels you choose below, and nothing else."
            }
            Self::PostMessages => {
                "It can write in those channels. Its messages are marked as from an agent."
            }
            Self::AddReactions => "It can react to messages with emoji.",
            Self::ReadMembers => {
                "It sees who is in the workspace: names and roles, never email addresses."
            }
            Self::CreateThreads => "It can start a thread under a message.",
        }
    }

    /// Works in particular channels (so needs some chosen).
    #[must_use]
    pub fn in_channels(self) -> bool {
        self != Self::ReadMembers
    }
}

/// How long a grant lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expiry {
    Hour,
    Day,
    #[default]
    ThirtyDays,
    UntilRevoked,
}

impl Expiry {
    pub const ALL: [Self; 4] = [Self::Hour, Self::Day, Self::ThirtyDays, Self::UntilRevoked];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Hour => "1 hour",
            Self::Day => "1 day",
            Self::ThirtyDays => "30 days",
            Self::UntilRevoked => "Until revoked",
        }
    }
}

/// A connected agent and what it was granted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub agent: AgentInfo,
    pub scopes: Vec<Scope>,
    pub channels: Vec<&'static str>,
    pub expiry: Expiry,
    /// Paused by someone (its own switch).
    pub paused: bool,
}

/// What an activity entry records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Posted,
    Reacted,
    Read,
    CreatedThread,
    AskedApproval,
    Connected,
    Approved,
    Denied,
    Paused,
    Stopped,
}

/// One thing an agent did (or that was done to it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub id: u32,
    pub agent: SharedString,
    pub kind: ActionKind,
    /// "posted in #deploys".
    pub summary: String,
    /// More, shown when the row is expanded.
    pub details: Vec<String>,
    pub minutes_ago: u32,
}

/// An action waiting for a human.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub id: u32,
    pub agent: SharedString,
    /// "Post a message".
    pub action: String,
    /// "#deploys".
    pub place: String,
    pub preview: String,
    pub minutes_ago: u32,
}

/// "now", "4 min ago", "2 h ago", "3 d ago".
#[must_use]
pub fn ago(minutes: u32) -> String {
    match minutes {
        0 => "now".into(),
        m if m < 60 => format!("{m} min ago"),
        m if m < 60 * 24 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / 60 / 24),
    }
}

/// Everything the agents screens show.
pub struct Agents {
    connected: Vec<Connected>,
    activity: Vec<Activity>,
    approvals: Vec<Approval>,
    stopped: bool,
    next_id: u32,
}

impl Default for Agents {
    fn default() -> Self {
        Self::new()
    }
}

fn activity(
    id: u32,
    agent: &str,
    kind: ActionKind,
    summary: &str,
    details: &[&str],
    minutes_ago: u32,
) -> Activity {
    Activity {
        id,
        agent: agent.to_owned().into(),
        kind,
        summary: summary.into(),
        details: details.iter().map(|d| (*d).to_owned()).collect(),
        minutes_ago,
    }
}

impl Agents {
    /// The mock workspace: two agents connected, a day of activity, three
    /// actions waiting.
    #[must_use]
    pub fn new() -> Self {
        let release = catalogue(0);
        let notes = catalogue(1);
        let (r, n) = ("Release assistant", "Notes taker");
        let priya = mock::person_by_id("priya").name;
        let activity = vec![
            activity(
                9,
                r,
                ActionKind::AskedApproval,
                "asked to post release notes in #deploys",
                &["Waiting in Pending approvals.", "Request 7f3a"],
                4,
            ),
            activity(
                8,
                n,
                ActionKind::Read,
                "read #design",
                &[
                    "Read 42 messages since yesterday 17:00.",
                    "Scope: read messages in chosen channels",
                ],
                12,
            ),
            activity(
                7,
                r,
                ActionKind::Reacted,
                "reacted 🎉 in #deploys",
                &[
                    &format!("On {priya}'s message \u{201c}0.9.3 is out\u{201d}."),
                    "Scope: add reactions",
                ],
                26,
            ),
            activity(
                6,
                n,
                ActionKind::Posted,
                "posted in #design",
                &[
                    "\u{201c}Notes from the type review: keep Inter for UI, try the new mono for code. Owners: Lukas and Priya.\u{201d}",
                    "Approved by Ada before posting.",
                ],
                58,
            ),
            activity(
                5,
                r,
                ActionKind::CreatedThread,
                "started a thread in #dev-ops",
                &[
                    "\u{201c}Rollout checklist for 0.9.3\u{201d}",
                    "Scope: create threads",
                ],
                95,
            ),
            activity(
                4,
                r,
                ActionKind::Posted,
                "posted in #deploys",
                &[
                    "\u{201c}0.9.2 release notes: faster search, fixed unread counts on mobile.\u{201d}",
                    "Approved by Priya before posting.",
                ],
                60 * 26,
            ),
            activity(
                3,
                n,
                ActionKind::Connected,
                "was connected by Ada",
                &[
                    "Scopes: read messages in #design, post messages.",
                    "Expires in 30 days.",
                ],
                60 * 24 * 3,
            ),
        ];
        let approvals = vec![
            Approval {
                id: 101,
                agent: r.into(),
                action: "Post a message".into(),
                place: "#deploys".into(),
                preview: "0.9.3 release notes: presence is faster, threads keep their scroll, and the System Console shows mailbox depth.".into(),
                minutes_ago: 4,
            },
            Approval {
                id: 102,
                agent: n.into(),
                action: "Post a message".into(),
                place: "#design".into(),
                preview: "Summary of today's critique: the empty states need one action each; icons stay at 16 px in menus.".into(),
                minutes_ago: 18,
            },
            Approval {
                id: 103,
                agent: r.into(),
                action: "Create a thread".into(),
                place: "#dev-ops".into(),
                preview: "Rollback plan for 0.9.3".into(),
                minutes_ago: 41,
            },
        ];
        Self {
            connected: vec![
                Connected {
                    agent: release,
                    scopes: vec![
                        Scope::ReadMessages,
                        Scope::PostMessages,
                        Scope::AddReactions,
                        Scope::CreateThreads,
                    ],
                    channels: vec!["deploys", "dev-ops"],
                    expiry: Expiry::UntilRevoked,
                    paused: false,
                },
                Connected {
                    agent: notes,
                    scopes: vec![Scope::ReadMessages, Scope::PostMessages],
                    channels: vec!["design"],
                    expiry: Expiry::ThirtyDays,
                    paused: false,
                },
            ],
            activity,
            approvals,
            stopped: false,
            next_id: 1_000,
        }
    }

    #[must_use]
    pub fn connected(&self) -> &[Connected] {
        &self.connected
    }

    #[must_use]
    pub fn is_connected(&self, name: &str) -> bool {
        self.connected.iter().any(|c| c.agent.name == name)
    }

    /// Newest first.
    #[must_use]
    pub fn activity(&self) -> &[Activity] {
        &self.activity
    }

    /// Oldest first (the order they arrived).
    #[must_use]
    pub fn approvals(&self) -> &[Approval] {
        &self.approvals
    }

    /// The kill switch is on.
    #[must_use]
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn log(
        &mut self,
        agent: SharedString,
        kind: ActionKind,
        summary: String,
        details: Vec<String>,
    ) {
        let id = self.id();
        self.activity.insert(
            0,
            Activity {
                id,
                agent,
                kind,
                summary,
                details,
                minutes_ago: 0,
            },
        );
    }

    /// Connects `agent` (or changes its grant), records it, and queues
    /// its first post for approval.
    pub fn grant(
        &mut self,
        agent: AgentInfo,
        scopes: Vec<Scope>,
        channels: Vec<&'static str>,
        expiry: Expiry,
        cx: &mut Context<Self>,
    ) {
        let name = agent.name.clone();
        let place = channels
            .first()
            .map_or_else(|| "a direct message".to_owned(), |c| format!("#{c}"));
        let scope_list = scopes
            .iter()
            .map(|s| s.label().to_lowercase())
            .collect::<Vec<_>>()
            .join(", ");
        let channel_list = if channels.is_empty() {
            "no channels".to_owned()
        } else {
            channels
                .iter()
                .map(|c| format!("#{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let entry = Connected {
            agent,
            scopes,
            channels,
            expiry,
            paused: false,
        };
        match self.connected.iter_mut().find(|c| c.agent.name == name) {
            Some(c) => *c = entry,
            None => self.connected.push(entry),
        }
        self.log(
            name.clone(),
            ActionKind::Connected,
            "was connected by you".into(),
            vec![
                format!("Scopes: {scope_list}."),
                format!("Channels: {channel_list}."),
                match expiry {
                    Expiry::UntilRevoked => "Lasts until revoked.".to_owned(),
                    e => format!("Expires in {}.", e.label()),
                },
            ],
        );
        let id = self.id();
        self.approvals.push(Approval {
            id,
            agent: name.clone(),
            action: "Post a message".into(),
            place: place.clone(),
            preview: format!("Hello! I'm {name}. I'll only post here after someone approves it."),
            minutes_ago: 0,
        });
        self.log(
            name,
            ActionKind::AskedApproval,
            format!("asked to post an introduction in {place}"),
            vec!["Waiting in Pending approvals.".into()],
        );
        cx.notify();
    }

    /// Approves waiting action `id`: it happens, and is recorded.
    pub fn approve(&mut self, id: u32, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.approvals.iter().position(|a| a.id == id) else {
            return false;
        };
        let a = self.approvals.remove(ix);
        let (kind, summary) = if a.action == "Create a thread" {
            (
                ActionKind::CreatedThread,
                format!("started a thread in {}", a.place),
            )
        } else {
            (ActionKind::Posted, format!("posted in {}", a.place))
        };
        self.log(
            a.agent,
            kind,
            summary,
            vec![
                format!("\u{201c}{}\u{201d}", a.preview),
                "Approved by you.".into(),
            ],
        );
        cx.notify();
        true
    }

    /// Denies waiting action `id`, with an optional reason the agent is
    /// told.
    pub fn deny(&mut self, id: u32, reason: &str, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.approvals.iter().position(|a| a.id == id) else {
            return false;
        };
        let a = self.approvals.remove(ix);
        let mut details = vec![format!("\u{201c}{}\u{201d}", a.preview)];
        details.push(if reason.trim().is_empty() {
            "Denied by you. No reason given.".to_owned()
        } else {
            format!("Denied by you: {}", reason.trim())
        });
        self.log(
            a.agent,
            ActionKind::Denied,
            format!("was denied: {} in {}", a.action.to_lowercase(), a.place),
            details,
        );
        cx.notify();
        true
    }

    /// The kill switch: every agent stops at once.
    pub fn stop_all(&mut self, cx: &mut Context<Self>) {
        if !self.stopped {
            self.stopped = true;
            self.log(
                "All agents".into(),
                ActionKind::Stopped,
                "were stopped by you".into(),
                vec!["Nothing runs until someone resumes them.".into()],
            );
            cx.notify();
        }
    }

    pub fn resume_all(&mut self, cx: &mut Context<Self>) {
        if self.stopped {
            self.stopped = false;
            self.log(
                "All agents".into(),
                ActionKind::Connected,
                "were resumed by you".into(),
                Vec::new(),
            );
            cx.notify();
        }
    }

    /// Pauses (or resumes) one agent.
    pub fn set_paused(&mut self, name: &str, paused: bool, cx: &mut Context<Self>) {
        let Some(c) = self.connected.iter_mut().find(|c| c.agent.name == name) else {
            return;
        };
        if c.paused == paused {
            return;
        }
        c.paused = paused;
        let agent = c.agent.name.clone();
        self.log(
            agent,
            ActionKind::Paused,
            if paused {
                "was paused by you".into()
            } else {
                "was resumed by you".into()
            },
            Vec::new(),
        );
        cx.notify();
    }

    #[must_use]
    pub fn is_paused(&self, name: &str) -> bool {
        self.connected
            .iter()
            .any(|c| c.agent.name == name && c.paused)
    }
}
