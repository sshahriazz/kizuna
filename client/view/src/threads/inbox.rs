//! The threads inbox (9.4; the sample's Threads screen): the followed
//! threads as cards, newest activity first, with how many have new
//! replies.

use std::collections::BTreeSet;
use std::sync::Arc;

use kizuna_client_core::backend::{FollowedThread, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::{ThreadRef, words};
use crate::body::Body;
use crate::channel::{Calendar, ChannelArgs, Face, Minute, excerpt};
use crate::{Rows, ViewModel, Window};

/// Whose inbox, which cards are in view, and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxArgs {
    /// The open workspace's threads (`None`: every workspace's, and DMs').
    pub workspace: Option<WorkspaceId>,
    pub window: Window,
    /// The wall clock's minute, the host's: "last 2 h ago".
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// Where the inbox is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboxState {
    /// Not asked for yet (another workspace's is kept), or the first page
    /// is on its way: the skeleton. The view asks as it shows.
    Loading,
    /// The first page failed: the screen error with Try again.
    Failed,
    /// Loaded: the cards (none: the empty state).
    Ready,
}

/// A followed thread, as its card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadCard {
    /// What opening it shows.
    pub open: ThreadRef,
    /// "#design" (empty where the channel isn't known here: a DM's).
    pub place: String,
    /// New replies since it was read.
    pub unread: bool,
    /// Who wrote the root (`None`: it is gone).
    pub author: Option<Face>,
    /// When the root was written ("09:14", "Yesterday 17:42"; empty when
    /// it is gone).
    pub time: String,
    /// The root's words on one line, or that it is gone.
    pub text: String,
    /// Up to three who replied, newest first, and how many did.
    pub faces: Vec<Face>,
    pub repliers: usize,
    /// "12 replies · last 2 h ago".
    pub summary: String,
    /// What type-ahead matches and the keyboard keeps its place by:
    /// "#design, Priya Raman: Much calmer…" (no counts or times, which
    /// move).
    pub key: String,
    /// "#design, Priya Raman: Much calmer…, 12 replies, last reply 3
    /// minutes ago, unread".
    pub a11y_label: String,
}

/// The threads inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxModel {
    pub state: InboxState,
    /// Why the first page (or the next) failed, the server's words.
    pub error: Option<String>,
    /// How many have new replies (the server's count, with what was read
    /// and replied since).
    pub unread: u32,
    /// "All caught up", "3 with new replies".
    pub unread_label: String,
    /// The cards in the window (`total`: every loaded one).
    pub cards: Rows<ThreadCard>,
    /// More past the last loaded one (the view asks as the end nears).
    pub more: bool,
    /// The next page is on its way (not the first page asked again).
    pub loading_more: bool,
    /// `error` is the next page's (its Try again asks for that page; else
    /// for the first).
    pub more_failed: bool,
    /// A loaded card has new replies: Mark all read has something to do
    /// (it reads the loaded ones).
    pub mark_all: bool,
}

impl ViewModel for InboxModel {
    type Args = InboxArgs;

    fn topics(engine: &Engine, args: &InboxArgs) -> Vec<Topic> {
        // People: names and faces (a card marks nobody as you); ReadStates
        // and each row's head: new replies; each row's workspace's
        // channels and access: the place, and the names mentions show.
        let mut topics = vec![Topic::Threads, Topic::ReadStates, Topic::People];
        let rows = engine.threads().inbox();
        topics.extend(rows.iter().map(|r| Topic::Head(r.thread.id)));
        let workspaces: BTreeSet<WorkspaceId> = rows
            .iter()
            .filter_map(|r| r.thread.workspace)
            .chain(args.workspace)
            .collect();
        for ws in workspaces {
            topics.extend([Topic::Channels(ws), Topic::Access(ws)]);
        }
        topics
    }

    fn build(engine: &Engine, args: &InboxArgs) -> Self {
        let threads = engine.threads();
        let ours = threads.wanted() && threads.first_page().workspace == args.workspace;
        let state = match (ours && threads.loaded(), threads.error()) {
            (true, _) => InboxState::Ready,
            (false, Some(_)) if ours && !threads.fetching() => InboxState::Failed,
            (false, _) => InboxState::Loading,
        };
        let rows = if state == InboxState::Ready {
            threads.inbox()
        } else {
            &[]
        };
        let cards = Rows::collect(args.window, rows.len(), rows.iter(), |_, row| {
            card(engine, args, row)
        });
        let unread = if state == InboxState::Ready {
            engine.followed_threads_unread_count()
        } else {
            0
        };
        Self {
            state,
            error: threads.error().filter(|_| ours).map(str::to_owned),
            unread,
            unread_label: words::unread_summary(unread),
            cards,
            more: state == InboxState::Ready && threads.next_page().is_some(),
            loading_more: state == InboxState::Ready && threads.fetching_more(),
            more_failed: threads.failed_more(),
            mark_all: rows.iter().any(|r| engine.followed_thread_unread(r)),
        }
    }
}

/// `row`'s card.
fn card(engine: &Engine, args: &InboxArgs, row: &FollowedThread) -> ThreadCard {
    let open = ThreadRef::of(&row.thread);
    let people = engine.people();
    let calendar = args.calendar.as_ref();
    let now_ms = args.now.unix_ms();
    let place = super::place(engine, open.workspace, open.channel).unwrap_or_default();
    let (author, time, text) = match &row.root {
        Some(root) => {
            let text = if root.unreadable {
                words::ROOT_UNREADABLE.to_owned()
            } else {
                let read_in = ChannelArgs {
                    channel: open.channel,
                    workspace: open.workspace,
                    window: Window::default(),
                    now: args.now,
                    calendar: Arc::clone(&args.calendar),
                };
                excerpt(engine, &read_in, &Body::plain(root.text.clone()))
            };
            let time = calendar
                .time(root.created_at_ms, calendar.day(now_ms))
                .label;
            (Some(Face::of(people, None, root.author)), time, text)
        }
        None => (None, String::new(), words::ROOT_DELETED.to_owned()),
    };
    let last = (row.last_reply_at_ms > 0).then(|| calendar.ago(row.last_reply_at_ms, now_ms));
    let (summary, spoken) = words::summary(row.reply_count, last);
    let unread = engine.followed_thread_unread(row);
    let said = match &author {
        Some(face) => format!("{}: {text}", face.name),
        None => text.clone(),
    };
    let key = if place.is_empty() {
        said
    } else {
        format!("{place}, {said}")
    };
    let mut a11y_label = format!("{key}, {spoken}");
    if unread {
        a11y_label.push_str(", ");
        a11y_label.push_str(words::UNREAD_SPOKEN);
    }
    ThreadCard {
        open,
        place,
        unread,
        author,
        time,
        text,
        faces: row
            .recent_authors
            .iter()
            .take(3)
            .map(|id| Face::of(people, None, *id))
            .collect(),
        repliers: row.recent_authors.len(),
        summary,
        key,
        a11y_label,
    }
}
