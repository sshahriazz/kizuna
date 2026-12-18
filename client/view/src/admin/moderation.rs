//! Moderation (slice 10.4; the sample's `admin.moderation`): slow mode per channel; automod
//! (links from new members, the word filter and its words); the held messages waiting for a
//! moderator (approve or reject); the bans in force ("Bans · 3", newest first, a page at a
//! time) and the timeouts in force, each lifted from here.
//!
//! - **Topics:** [`Topic::Channels`] (slow mode), [`Topic::Access`] (automod, bans, timeouts,
//!   what the person may do), [`Topic::Held`] (the review queue), [`Topic::People`] (names).

use std::sync::Arc;

use kizuna_client_core::backend::conversation::limits::SLOWMODE_CHOICES;
use kizuna_client_core::backend::{Allowed, ChannelId, HeldId, HeldStatus, PersonId, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::Fetch;

use super::words as w;
use super::{Loading, May, name_of, owns};
use crate::ViewModel;
use crate::channel::Calendar;
use crate::people::times::when;

/// The capabilities and channel permissions each part needs.
pub const MANAGE_WORKSPACE: &str = "manage_workspace";
pub const MANAGE_MESSAGES: &str = "manage_messages";
pub const BAN_MEMBERS: &str = "ban_members";
pub const TIMEOUT_MEMBERS: &str = "timeout_members";
pub const MANAGE: &str = "manage";

/// Which workspace, and the person's calendar and minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationArgs {
    pub workspace: WorkspaceId,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// A channel's slow mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlowRow {
    pub channel: ChannelId,
    /// "#general".
    pub label: String,
    /// Among [`SLOWMODE_CHOICES`].
    pub choice: usize,
    /// "Slow mode in #general: Off".
    pub a11y_label: String,
    pub may: May,
}

/// Automod as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automod {
    pub block_links: bool,
    pub new_member_minutes: u32,
    /// "People who joined in the last 10 minutes can't post links."
    pub links_about: String,
    pub word_filter: bool,
    /// One per line, as the field shows them.
    pub words: String,
    pub may: May,
}

/// A held message waiting for a moderator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRow {
    pub id: HeldId,
    pub author: String,
    /// "#general".
    pub channel: String,
    /// What it says; "This message can't be opened now." when it can't.
    pub text: String,
    /// "Matched “free”".
    pub matched: String,
    /// "09:14".
    pub held_at: String,
    /// "Priya Raman in #general, 09:14: Free gift cards. Matched “free”".
    pub a11y_label: String,
}

/// Someone banned, or timed out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanctionRow {
    pub person: PersonId,
    pub name: String,
    /// "@promo.deals"; empty: no username.
    pub handle: String,
    /// A ban's reason, or "Until 15:00" for a timeout.
    pub detail: String,
    /// "promo.deals, spam links".
    pub a11y_label: String,
}

/// The moderation page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationModel {
    pub workspace: WorkspaceId,
    pub slow: Vec<SlowRow>,
    pub automod_state: Loading,
    pub automod: Option<Automod>,
    pub held_state: Loading,
    /// "Held for review · 2".
    pub held_title: String,
    pub held: Vec<HeldRow>,
    pub held_more: bool,
    pub may_review: May,
    pub bans_state: Loading,
    /// "Bans · 3".
    pub bans_title: String,
    pub bans: Vec<SanctionRow>,
    pub bans_more: bool,
    pub may_unban: May,
    pub timeouts: Vec<SanctionRow>,
    pub may_end_timeout: May,
}

/// "Off", "5 s", "1 min", "1 h": a slow mode choice's words.
#[must_use]
pub fn slowmode_label(seconds: u32) -> String {
    match seconds {
        0 => w::OFF.to_owned(),
        s if s < 60 => format!("{s} s"),
        s if s < 3_600 => format!("{} min", s / 60),
        s => format!("{} h", s / 3_600),
    }
}

/// "Loading", "Failed" or "Ready" from what came and the last error.
fn loading<T>(got: Option<T>, failed: bool) -> Loading {
    match (got.is_some(), failed) {
        (true, _) => Loading::Ready,
        (false, true) => Loading::Failed,
        (false, false) => Loading::Loading,
    }
}

impl ViewModel for ModerationModel {
    type Args = ModerationArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Workspaces,
            Topic::Channels(args.workspace),
            Topic::Access(args.workspace),
            Topic::Held(args.workspace),
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let ws = args.workspace;
        let access = engine.access();
        let you_own = owns(engine, ws);
        let may = |capability: &str| {
            if you_own {
                May::yes()
            } else {
                May::of(engine, ws, capability)
            }
        };
        let known = access.permissions(ws).is_some();
        let slow = engine.channels().get(ws).map_or_else(Vec::new, |l| {
            l.channels
                .iter()
                .map(|c| {
                    let label = format!("#{}", c.name);
                    let choice = SLOWMODE_CHOICES
                        .iter()
                        .position(|s| *s == c.slowmode_seconds)
                        .unwrap_or(0);
                    let manage = |p: &str| access.may_in(ws, c.id, p);
                    let may = if you_own || !known {
                        May::yes()
                    } else {
                        match (manage(MANAGE), manage(MANAGE_MESSAGES)) {
                            (Allowed::Yes, _) | (_, Allowed::Yes) => May::yes(),
                            (no, _) => May::no(no.why_not().unwrap_or(w::NOT_ALLOWED)),
                        }
                    };
                    SlowRow {
                        a11y_label: format!(
                            "{} {label}: {}",
                            w::SLOW_MODE_IN,
                            slowmode_label(c.slowmode_seconds)
                        ),
                        channel: c.id,
                        label,
                        choice,
                        may,
                    }
                })
                .collect()
        });
        let rules = access.automod(ws);
        let automod_state = loading(rules, access.error(Fetch::Automod(ws)).is_some());
        let automod = rules.map(|r| Automod {
            block_links: r.block_links_from_new_members,
            new_member_minutes: r.new_member_minutes,
            links_about: w::links_about(r.new_member_minutes),
            word_filter: r.word_filter_enabled,
            words: r.words.join("\n"),
            may: may(MANAGE_WORKSPACE),
        });
        let store = engine.held_messages();
        let held_state = if store.loaded(ws) {
            Loading::Ready
        } else if store.error(ws).is_some() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        let today = args.calendar.day(args.now_ms);
        let channel_label = |id: ChannelId| {
            engine
                .channels()
                .get(ws)
                .and_then(|l| l.channels.iter().find(|c| c.id == id))
                .map_or_else(|| w::A_CHANNEL.to_owned(), |c| format!("#{}", c.name))
        };
        let held: Vec<HeldRow> = store
            .get(ws)
            .iter()
            .filter(|h| h.status == HeldStatus::Pending)
            .map(|h| {
                let author = name_of(engine, h.author);
                let channel = channel_label(h.channel);
                let text = h.text.clone().unwrap_or_else(|| w::CANT_OPEN.to_owned());
                let matched = format!("{} “{}”", w::MATCHED, h.matched);
                let held_at = args.calendar.time(h.held_at_ms, today).label;
                HeldRow {
                    a11y_label: format!(
                        "{author} {} {channel}, {held_at}: {text}. {matched}",
                        w::IN
                    ),
                    id: h.id,
                    author,
                    channel,
                    text,
                    matched,
                    held_at,
                }
            })
            .collect();
        let bans = access.bans(ws);
        let bans_state = loading(bans, access.error(Fetch::Bans(ws)).is_some());
        let ban_rows = bans.map_or_else(Vec::new, |b| {
            b.bans
                .iter()
                .filter(|ban| ban.lifted_at_ms.is_none())
                .map(|ban| {
                    let name = [&ban.display_name, &ban.username]
                        .into_iter()
                        .map(|s| s.trim())
                        .find(|s| !s.is_empty())
                        .map_or_else(|| name_of(engine, ban.person), str::to_owned);
                    let handle = if ban.username.is_empty() {
                        String::new()
                    } else {
                        format!("@{}", ban.username)
                    };
                    let detail = if ban.reason.is_empty() {
                        w::NO_REASON.to_owned()
                    } else {
                        ban.reason.clone()
                    };
                    SanctionRow {
                        a11y_label: format!("{name}, {detail}"),
                        person: ban.person,
                        name,
                        handle,
                        detail,
                    }
                })
                .collect()
        });
        let timeouts = bans.map_or_else(Vec::new, |b| {
            b.timeouts
                .iter()
                .filter_map(|t| Some((t, t.until_ms.filter(|u| *u > args.now_ms)?)))
                .map(|(t, until)| {
                    let name = name_of(engine, t.person);
                    let detail =
                        format!("{} {}", w::UNTIL, when(&args.calendar, until, args.now_ms));
                    SanctionRow {
                        a11y_label: format!("{name}, {}", detail.to_lowercase()),
                        person: t.person,
                        name,
                        handle: String::new(),
                        detail,
                    }
                })
                .collect()
        });
        Self {
            workspace: ws,
            slow,
            automod_state,
            automod,
            held_state,
            held_title: format!("{} · {}", w::HELD, store.total(ws)),
            held_more: store.next_page(ws).is_some(),
            held,
            may_review: may(MANAGE_MESSAGES),
            bans_state,
            bans_title: format!(
                "{} · {}",
                w::BANS,
                w::number(bans.map_or(0, |b| b.total).into())
            ),
            bans_more: bans.is_some_and(|b| b.more),
            bans: ban_rows,
            may_unban: may(BAN_MEMBERS),
            timeouts,
            may_end_timeout: may(TIMEOUT_MEMBERS),
        }
    }
}
