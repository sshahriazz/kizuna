//! Conversations as the message pane sees them: messages, and the rows the
//! list shows (day dividers, the "New messages" divider and the messages).
//!
//! Mock: every conversation's history is made up from a seed, so the same
//! conversation always reads the same; #design ends with one of everything
//! a message can be (replies, threads, reactions, attachments, link cards,
//! code, mentions, edits, deletions and system messages).

use kizuna_client_core::mock;

/// A message's id, unique in its conversation.
pub type Id = u32;

/// What the pane shows: a channel, a direct conversation, or the thread
/// under one of their messages (or under a forum post).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Conversation {
    Channel(&'static str),
    Dm(&'static str),
    /// The replies to message `Id` of `Parent`.
    Thread(Parent, Id),
}

/// Where a thread lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Parent {
    Channel(&'static str),
    Dm(&'static str),
    /// A forum post (the post is the thread's first message).
    Post(&'static str),
}

impl Parent {
    /// The conversation the thread is in (a post's: its forum channel).
    #[must_use]
    pub fn conversation(self) -> Conversation {
        match self {
            Self::Channel(id) => Conversation::Channel(id),
            Self::Dm(id) => Conversation::Dm(id),
            Self::Post(_) => Conversation::Channel(FORUM),
        }
    }

    /// The parent of a thread in `conversation` (a channel or a DM).
    #[must_use]
    pub fn of(conversation: Conversation) -> Option<Self> {
        match conversation {
            Conversation::Channel(id) => Some(Self::Channel(id)),
            Conversation::Dm(id) => Some(Self::Dm(id)),
            Conversation::Thread(..) => None,
        }
    }
}

/// The forum channel the posts are in.
pub const FORUM: &str = "ideas";

impl Conversation {
    /// `"#design"`, `"Mei Chen"`; a thread: its parent's (a post: its
    /// title).
    #[must_use]
    pub fn title(self) -> String {
        match self {
            Self::Channel(id) => format!("#{}", mock::channel_by_id(id).name),
            Self::Dm(id) => mock::dm_title(mock::dm_by_id(id)),
            Self::Thread(Parent::Post(id), _) => mock::forum_post(id).title.to_owned(),
            Self::Thread(parent, _) => parent.conversation().title(),
        }
    }

    /// Who is in it (a DM's people, with you).
    #[must_use]
    pub fn people(self) -> Vec<&'static str> {
        match self {
            Self::Channel(_) => mock::PEOPLE.iter().map(|p| p.id).collect(),
            Self::Dm(id) => {
                let mut people = mock::dm_by_id(id).with.to_vec();
                people.push(mock::ME);
                people
            }
            Self::Thread(parent, _) => parent.conversation().people(),
        }
    }

    /// Whether it is a thread.
    #[must_use]
    pub fn is_thread(self) -> bool {
        matches!(self, Self::Thread(..))
    }

    fn seed(self) -> u64 {
        let (id, extra) = match self {
            Self::Channel(id) | Self::Dm(id) => (id, 0),
            Self::Thread(Parent::Channel(id) | Parent::Dm(id) | Parent::Post(id), root) => {
                (id, u64::from(root) + 1)
            }
        };
        id.bytes().fold(0xcbf2_9ce4_8422_2325_u64 ^ extra, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
    }
}

/// Who may post, and how often.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posting {
    Open,
    /// One message per this many seconds.
    Slow(u32),
    /// Nobody here may post (why, in words).
    Closed(&'static str),
}

/// Who may post in `conversation` (mock rules).
#[must_use]
pub fn posting(conversation: Conversation) -> Posting {
    match conversation {
        Conversation::Thread(parent, _) => posting(parent.conversation()),
        Conversation::Channel("general") => Posting::Slow(30),
        Conversation::Channel("deploys") => {
            Posting::Closed("Only the release pipeline posts in #deploys.")
        }
        _ => Posting::Open,
    }
}

/// Who is typing in `conversation` right now (mock: always the same).
#[must_use]
pub fn typing(conversation: Conversation) -> &'static [&'static str] {
    match conversation {
        Conversation::Channel("design") => &["mei"],
        Conversation::Channel("general") => &["sofia", "yusuf", "kwame"],
        Conversation::Dm("dm-launch") => &["mateo", "elena"],
        _ => &[],
    }
}

/// "Mei Chen is typing…", "Mateo and Elena are typing…".
#[must_use]
pub fn typing_text(people: &[&str]) -> Option<String> {
    let first = |id: &str| {
        let name = mock::person_by_id(id).name;
        name.split(' ').next().unwrap_or(name).to_owned()
    };
    match people {
        [] => None,
        [one] => Some(format!("{} is typing…", mock::person_by_id(one).name)),
        [a, b] => Some(format!("{} and {} are typing…", first(a), first(b))),
        _ => Some("Several people are typing…".to_owned()),
    }
}

// ── messages ────────────────────────────────────────────────────────────────

/// Inline content of a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Bold(String),
    Code(String),
    Link {
        text: String,
        url: String,
    },
    /// A person, by id.
    Mention(&'static str),
}

/// A block of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Code { lang: String, text: String },
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Blocks(Vec<Block>),
    /// Deleted: only a tombstone stays.
    Deleted,
    /// Something that happened ("joined #design"), after its actor's name.
    System(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: &'static str,
    /// Who reacted, by id.
    pub by: Vec<&'static str>,
}

/// Replies in a message's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub replies: u32,
    /// Minutes since the last reply.
    pub last: u32,
    /// Who replied (the first few show as avatars).
    pub people: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attachment {
    /// An image (mock: a tinted placeholder of its size).
    Image {
        name: String,
        width: u32,
        height: u32,
    },
    File {
        name: String,
        bytes: u64,
    },
}

impl Attachment {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Image { name, .. } | Self::File { name, .. } => name,
        }
    }
}

/// A link's preview card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfurl {
    pub site: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub url: &'static str,
}

/// Whether a message reached the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Delivery {
    #[default]
    Sent,
    /// On its way: the server hasn't answered yet.
    Sending,
    /// Written while offline or reconnecting: it waits in the outbox and
    /// is sent when the connection is back.
    Queued,
    /// The server couldn't take it: Retry from its actions (or the row).
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: Id,
    /// Its author (a system message's actor), by id.
    pub author: &'static str,
    /// Days before today.
    pub day: u32,
    /// Minutes after midnight.
    pub minute: u32,
    pub body: Body,
    pub edited: bool,
    pub reply_to: Option<Id>,
    pub thread: Option<Thread>,
    pub reactions: Vec<Reaction>,
    pub attachments: Vec<Attachment>,
    pub unfurl: Option<Unfurl>,
    pub pinned: bool,
    pub delivery: Delivery,
}

impl Message {
    fn new(id: Id, author: &'static str, day: u32, minute: u32, body: Body) -> Self {
        Self {
            id,
            author,
            day,
            minute,
            body,
            edited: false,
            reply_to: None,
            thread: None,
            reactions: Vec::new(),
            attachments: Vec::new(),
            unfurl: None,
            pinned: false,
            delivery: Delivery::Sent,
        }
    }

    /// `"10:42"`.
    #[must_use]
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.minute / 60, self.minute % 60)
    }

    #[must_use]
    pub fn is_system(&self) -> bool {
        matches!(self.body, Body::System(_))
    }

    #[must_use]
    pub fn is_deleted(&self) -> bool {
        matches!(self.body, Body::Deleted)
    }

    /// The text as a line of plain text (mentions as "@Name").
    #[must_use]
    pub fn plain_text(&self) -> String {
        match &self.body {
            Body::Deleted => "This message was deleted.".to_owned(),
            Body::System(text) => format!("{} {text}", mock::person_by_id(self.author).name),
            Body::Blocks(blocks) => blocks
                .iter()
                .map(|b| match b {
                    Block::Paragraph(inlines) => inlines.iter().map(inline_text).collect(),
                    Block::Code { text, .. } => text.clone(),
                })
                .collect::<Vec<String>>()
                .join("\n"),
        }
    }

    /// Whether it mentions `person`.
    #[must_use]
    pub fn mentions(&self, person: &str) -> bool {
        let Body::Blocks(blocks) = &self.body else {
            return false;
        };
        blocks.iter().any(|b| match b {
            Block::Paragraph(inlines) => inlines
                .iter()
                .any(|i| matches!(i, Inline::Mention(p) if *p == person)),
            Block::Code { .. } => false,
        })
    }

    /// Adds `person`'s `emoji`, or takes it back.
    pub fn toggle_reaction(&mut self, emoji: &'static str, person: &'static str) {
        match self.reactions.iter_mut().position(|r| r.emoji == emoji) {
            Some(ix) => {
                let r = &mut self.reactions[ix];
                if let Some(at) = r.by.iter().position(|p| *p == person) {
                    r.by.remove(at);
                    if r.by.is_empty() {
                        self.reactions.remove(ix);
                    }
                } else {
                    r.by.push(person);
                }
            }
            None => self.reactions.push(Reaction {
                emoji,
                by: vec![person],
            }),
        }
    }
}

fn inline_text(inline: &Inline) -> String {
    match inline {
        Inline::Text(t) | Inline::Bold(t) | Inline::Code(t) => t.clone(),
        Inline::Link { text, .. } => text.clone(),
        Inline::Mention(id) => format!("@{}", mock::person_by_id(id).name),
    }
}

// ── the log ─────────────────────────────────────────────────────────────────

/// A row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Days before today.
    Day(u32),
    /// A thread's replies start below (after its first message).
    Replies,
    /// Unread messages start below.
    New,
    /// The message at this index of [`Log::messages`].
    Message(usize),
}

/// A conversation's messages and the list's rows.
#[derive(Debug, Clone)]
pub struct Log {
    pub conversation: Conversation,
    pub messages: Vec<Message>,
    pub entries: Vec<Entry>,
    /// The first unread message.
    pub unread_from: Option<Id>,
    next_id: Id,
}

/// Messages a run of one author may span and stay grouped.
const GROUP_MINUTES: u32 = 5;

impl Log {
    /// The made-up history of `conversation`.
    #[must_use]
    pub fn mock(conversation: Conversation) -> Self {
        let people = conversation.people();
        let mut messages = filler(conversation, &people);
        let mut unread_from = None;
        if conversation == Conversation::Channel("design") {
            let first = u32::try_from(messages.len()).unwrap_or(0);
            let (showcase, new) = design(first);
            messages.extend(showcase);
            unread_from = Some(new);
        } else {
            let unread = match conversation {
                Conversation::Channel(id) => u32::from(mock::channel_by_id(id).unread) * 3,
                Conversation::Dm(id) => mock::dm_by_id(id).unread,
                Conversation::Thread(..) => 0,
            };
            if unread > 0 {
                let len = u32::try_from(messages.len()).unwrap_or(0);
                unread_from = Some(len.saturating_sub(unread));
            }
        }
        if let Conversation::Channel(id) = conversation {
            pin(&mut messages, mock::channel_by_id(id).pins as usize);
        }
        let next_id = u32::try_from(messages.len()).unwrap_or(0);
        let mut log = Self {
            conversation,
            messages,
            entries: Vec::new(),
            unread_from,
            next_id,
        };
        log.rebuild();
        log
    }

    /// The pinned messages, newest first.
    #[must_use]
    pub fn pinned(&self) -> Vec<&Message> {
        self.messages.iter().rev().filter(|m| m.pinned).collect()
    }

    /// Messages with attachments, newest first.
    #[must_use]
    pub fn with_files(&self) -> Vec<&Message> {
        self.messages
            .iter()
            .rev()
            .filter(|m| !m.attachments.is_empty() && !m.is_deleted())
            .collect()
    }

    /// The thread under `root` (a message of `parent`): the message, then
    /// its replies (made up from its thread summary).
    #[must_use]
    pub fn thread(parent: Parent, root: &Message) -> Self {
        let conversation = Conversation::Thread(parent, root.id);
        let summary = root.thread.clone();
        let mut first = root.clone();
        first.thread = None;
        first.reply_to = None;
        let mut messages = vec![first];
        if let Some(t) = summary {
            let people = if t.people.is_empty() {
                conversation.people()
            } else {
                t.people.clone()
            };
            let seed = conversation.seed();
            let n = t.replies;
            for i in 0..n {
                let s = mix(seed ^ u64::from(i));
                // The last reply was `t.last` minutes ago; earlier ones a
                // few minutes apart before it (all shown as today's).
                let ago = t.last.min(NOW) + (n - 1 - i) * 3;
                let minute = NOW.saturating_sub(ago);
                let author = pick(&people, mix(seed ^ u64::from(i / 2)));
                messages.push(Message::new(
                    root.id + 1 + i,
                    author,
                    0,
                    minute,
                    Body::Blocks(vec![para(vec![text(&sentence(s))])]),
                ));
            }
        }
        let next_id = messages.last().map_or(0, |m| m.id + 1);
        let mut log = Self {
            conversation,
            messages,
            entries: Vec::new(),
            unread_from: None,
            next_id,
        };
        log.rebuild();
        log
    }

    /// Forum post `id` as a thread: the post, then its replies.
    #[must_use]
    pub fn post(id: &'static str) -> Self {
        Self::thread(Parent::Post(id), &post_message(id))
    }

    /// The thread's first message, in a thread.
    #[must_use]
    pub fn root(&self) -> Option<&Message> {
        self.conversation
            .is_thread()
            .then(|| self.messages.first())
            .flatten()
    }

    /// Replies in a thread.
    #[must_use]
    pub fn replies(&self) -> usize {
        if self.conversation.is_thread() {
            self.messages.len().saturating_sub(1)
        } else {
            0
        }
    }

    /// A reply was sent in the thread under `id`: its summary counts it.
    pub fn replied(&mut self, id: Id) {
        if let Some(m) = self.message_mut(id) {
            let t = m.thread.get_or_insert_with(|| Thread {
                replies: 0,
                last: 0,
                people: Vec::new(),
            });
            t.replies += 1;
            t.last = 0;
            if !t.people.contains(&mock::ME) {
                t.people.push(mock::ME);
            }
        }
    }

    /// Lays out the rows again from the messages.
    pub fn rebuild(&mut self) {
        let mut entries = Vec::with_capacity(self.messages.len() + 16);
        let mut day = None;
        let thread = self.conversation.is_thread();
        for (ix, m) in self.messages.iter().enumerate() {
            if thread && ix == 1 {
                entries.push(Entry::Replies);
            }
            if day != Some(m.day) && !(thread && ix > 0) {
                entries.push(Entry::Day(m.day));
                day = Some(m.day);
            }
            if self.unread_from == Some(m.id) {
                entries.push(Entry::New);
            }
            entries.push(Entry::Message(ix));
        }
        self.entries = entries;
    }

    #[must_use]
    pub fn message(&self, id: Id) -> Option<&Message> {
        self.messages.iter().find(|m| m.id == id)
    }

    pub fn message_mut(&mut self, id: Id) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| m.id == id)
    }

    /// The message at row `position`, if the row is one.
    #[must_use]
    pub fn message_at(&self, position: usize) -> Option<&Message> {
        match self.entries.get(position)? {
            Entry::Message(ix) => self.messages.get(*ix),
            _ => None,
        }
    }

    /// The row showing message `id`.
    #[must_use]
    pub fn position_of(&self, id: Id) -> Option<usize> {
        self.entries.iter().position(|e| match e {
            Entry::Message(ix) => self.messages[*ix].id == id,
            _ => false,
        })
    }

    /// Whether the message at row `position` starts a run (shows its
    /// author's avatar and name): not right after a message by the same
    /// author a few minutes before.
    #[must_use]
    pub fn starts_group(&self, position: usize) -> bool {
        let Some(m) = self.message_at(position) else {
            return false;
        };
        let Some(prev) = position.checked_sub(1).and_then(|p| self.message_at(p)) else {
            return true;
        };
        m.is_system()
            || prev.is_system()
            || m.reply_to.is_some()
            || prev.author != m.author
            || prev.day != m.day
            || m.minute.saturating_sub(prev.minute) > GROUP_MINUTES
    }

    /// Your newest message that can be edited.
    #[must_use]
    pub fn last_own(&self) -> Option<Id> {
        self.messages
            .iter()
            .rev()
            .find(|m| m.author == mock::ME && matches!(m.body, Body::Blocks(_)))
            .map(|m| m.id)
    }

    /// Adds your message (now, today) and returns its id.
    pub fn send(
        &mut self,
        blocks: Vec<Block>,
        attachments: Vec<Attachment>,
        reply_to: Option<Id>,
        delivery: Delivery,
    ) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        let minute = self
            .messages
            .last()
            .filter(|m| m.day == 0)
            .map_or(NOW, |m| m.minute.max(NOW));
        let mut message = Message::new(id, mock::ME, 0, minute, Body::Blocks(blocks));
        message.attachments = attachments;
        message.reply_to = reply_to;
        message.delivery = delivery;
        self.messages.push(message);
        self.rebuild();
        id
    }
}

/// "Now" in the made-up day: 11:20.
pub const NOW: u32 = 11 * 60 + 20;

// ── dates ───────────────────────────────────────────────────────────────────

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [(&str, u32); 12] = [
    ("January", 31),
    ("February", 28),
    ("March", 31),
    ("April", 30),
    ("May", 31),
    ("June", 30),
    ("July", 31),
    ("August", 31),
    ("September", 30),
    ("October", 31),
    ("November", 30),
    ("December", 31),
];
/// The made-up today: Thursday, 3 December.
const TODAY: (usize, u32, usize) = (11, 3, 3);

/// A day divider's label: "Today", "Yesterday", "Monday", or "Wednesday,
/// November 18".
#[must_use]
pub fn day_label(days_ago: u32) -> String {
    let (mut month, mut day, _) = TODAY;
    for _ in 0..days_ago {
        if day == 1 {
            month = (month + 11) % 12;
            day = MONTHS[month].1;
        } else {
            day -= 1;
        }
    }
    let weekday = WEEKDAYS[(TODAY.2 + 7 * 53 - days_ago as usize % (7 * 53)) % 7];
    match days_ago {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => weekday.to_owned(),
        _ => format!("{weekday}, {} {day}", MONTHS[month].0),
    }
}

// ── made-up history ─────────────────────────────────────────────────────────

/// Messages before the showcase, per conversation.
const FILLER: u32 = 320;
/// Days the filler spans.
const FILLER_DAYS: u32 = 8;

const WORDS: [&str; 44] = [
    "the", "build", "is", "green", "again", "can", "someone", "review", "my", "change", "to",
    "deploy", "notes", "before", "lunch", "I", "think", "we", "should", "ship", "it", "today",
    "looks", "good", "thanks", "for", "fixing", "flaky", "test", "on", "staging", "meeting",
    "moved", "three", "design", "doc", "is", "ready", "please", "take", "a", "look", "here",
    "tomorrow",
];
const EMOJI: [&str; 6] = ["👍", "❤️", "😂", "🎉", "👀", "✅"];

/// SplitMix64.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn pick<T: Copy>(items: &[T], seed: u64) -> T {
    items[usize::try_from(seed % items.len() as u64).unwrap_or(0)]
}

fn filler(conversation: Conversation, people: &[&'static str]) -> Vec<Message> {
    let seed = conversation.seed();
    let per_day = FILLER / FILLER_DAYS;
    (0..FILLER)
        .map(|i| {
            let s = mix(seed ^ u64::from(i));
            // Runs of a few messages by one person.
            let author = pick(people, mix(seed ^ u64::from(i / 3)));
            let day = FILLER_DAYS - i / per_day;
            // From 09:00, a few minutes apart.
            let minute = 9 * 60 + (i % per_day) * 4 + u32::from(i % 3 != 0);
            let mut m = Message::new(
                i,
                author,
                day,
                minute,
                Body::Blocks(vec![Block::Paragraph(vec![Inline::Text(sentence(s))])]),
            );
            // Now and then a thread, often one you're in.
            if s % 29 == 3 {
                let mut with = vec![author];
                for k in 0..2 + s % 3 {
                    let p = pick(people, mix(s ^ (k + 7)));
                    if !with.contains(&p) {
                        with.push(p);
                    }
                }
                if s.is_multiple_of(2) && !with.contains(&mock::ME) {
                    with.push(mock::ME);
                }
                m.thread = Some(Thread {
                    replies: 2 + u32::try_from(s % 7).unwrap_or(0),
                    // Minutes since the last reply: older days, longer ago.
                    last: day * 24 * 60 + u32::try_from(s % 300).unwrap_or(0),
                    people: with,
                });
            }
            if s.is_multiple_of(7) {
                let by: Vec<&'static str> = (0..1 + s % 3).map(|k| pick(people, mix(s ^ k))).fold(
                    Vec::new(),
                    |mut v, p| {
                        if !v.contains(&p) {
                            v.push(p);
                        }
                        v
                    },
                );
                m.reactions.push(Reaction {
                    emoji: pick(&EMOJI, s >> 8),
                    by,
                });
            }
            m
        })
        .collect()
}

/// Pins `count` messages: the newest one with a thread (#design's, which
/// Mei pinned), then every 37th going back.
fn pin(messages: &mut [Message], count: usize) {
    let mut pinned = 0;
    if let Some(m) = messages
        .iter_mut()
        .rev()
        .find(|m| m.thread.is_some() && !m.is_system())
        .filter(|_| count > 0)
    {
        m.pinned = true;
        pinned += 1;
    }
    let len = messages.len();
    for k in 1..len {
        if pinned >= count {
            break;
        }
        let Some(at) = len.checked_sub(k * 37) else {
            break;
        };
        let m = &mut messages[at];
        if !m.pinned && !m.is_system() && !m.is_deleted() {
            m.pinned = true;
            pinned += 1;
        }
    }
}

/// Everyone, for a post's votes.
const ALL_PEOPLE: [&str; 14] = [
    "ada", "mei", "priya", "mateo", "lukas", "aiko", "noah", "sofia", "yusuf", "elena", "kwame",
    "hana", "omar", "lena",
];

/// A made-up sentence from `seed`.
fn sentence(seed: u64) -> String {
    let words = 3 + seed % 18;
    let mut text: String = (0..words)
        .map(|w| pick(&WORDS, mix(seed.wrapping_add(w))))
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(first) = text.get(..1) {
        let upper = first.to_uppercase();
        text.replace_range(..1, &upper);
    }
    text.push('.');
    text
}

/// A forum post as its thread's first message: the title in bold, then
/// what it's about, with its votes and replies.
#[must_use]
pub fn post_message(id: &'static str) -> Message {
    let post = mock::forum_post(id);
    let mut m = Message::new(
        0,
        post.author,
        post.posted,
        9 * 60 + 30,
        Body::Blocks(vec![
            para(vec![Inline::Bold(post.title.to_owned())]),
            para(vec![text(post.preview)]),
        ]),
    );
    if post.votes > 0 {
        let voters: Vec<&'static str> = ALL_PEOPLE
            .iter()
            .copied()
            .cycle()
            .take(usize::try_from(post.votes).unwrap_or(0))
            .collect();
        m.reactions = vec![Reaction {
            emoji: "👍",
            by: voters,
        }];
    }
    m.pinned = post.pinned;
    if post.replies > 0 {
        m.thread = Some(Thread {
            replies: post.replies,
            last: post.active,
            people: Vec::new(),
        });
    }
    m
}

fn text(s: &str) -> Inline {
    Inline::Text(s.to_owned())
}

fn para(inlines: Vec<Inline>) -> Block {
    Block::Paragraph(inlines)
}

/// #design's last messages: one of everything. Returns them and the first
/// unread one.
fn design(first: Id) -> (Vec<Message>, Id) {
    let id = |n: u32| first + n;
    let at = |h: u32, m: u32| h * 60 + m;
    let mut out = Vec::new();

    out.push(Message::new(
        id(0),
        "elena",
        1,
        at(16, 5),
        Body::System("joined #design.".into()),
    ));

    let mut m = Message::new(
        id(1),
        "mei",
        0,
        at(9, 2),
        Body::Blocks(vec![para(vec![
            text("Morning! The new "),
            Inline::Bold("rail spacing".into()),
            text(" is up for review: "),
            Inline::Link {
                text: "kizuna.example.org/design/rail".into(),
                url: "https://kizuna.example.org/design/rail".into(),
            },
        ])]),
    );
    m.unfurl = Some(Unfurl {
        site: "Kizuna design",
        title: "Rail spacing, take three",
        text: "Icons at 40 px with 8 px between them; the selected pill grows to 24 px.",
        url: "https://kizuna.example.org/design/rail",
    });
    m.reactions = vec![Reaction {
        emoji: "👀",
        by: vec!["priya", "lukas"],
    }];
    out.push(m);

    let mut m = Message::new(
        id(2),
        "mei",
        0,
        at(9, 3),
        Body::Blocks(vec![para(vec![text("Before and after:")])]),
    );
    m.attachments = vec![
        Attachment::Image {
            name: "rail-before.png".into(),
            width: 1280,
            height: 800,
        },
        Attachment::Image {
            name: "rail-after.png".into(),
            width: 1280,
            height: 800,
        },
    ];
    out.push(m);

    let mut m = Message::new(
        id(3),
        "priya",
        0,
        at(9, 14),
        Body::Blocks(vec![para(vec![
            text("Much calmer. "),
            Inline::Mention(mock::ME),
            text(" can you check the focus ring in high contrast?"),
        ])]),
    );
    m.thread = Some(Thread {
        replies: 12,
        last: 3,
        people: vec!["priya", "ada", "mei", "noah"],
    });
    m.reactions = vec![
        Reaction {
            emoji: "👍",
            by: vec!["mei", "lukas", mock::ME],
        },
        Reaction {
            emoji: "🎯",
            by: vec!["noah"],
        },
    ];
    out.push(m);

    let mut m = Message::new(
        id(4),
        "lukas",
        0,
        at(9, 31),
        Body::Blocks(vec![
            para(vec![
                text("The token change, for the record ("),
                Inline::Code("tokens.rs".into()),
                text("):"),
            ]),
            Block::Code {
                lang: "rust".into(),
                text: "pub const RAIL: f32 = 64.0;\npub const RAIL_ICON: f32 = 40.0;\npub const RAIL_GAP: f32 = 8.0;".into(),
            },
        ]),
    );
    m.edited = true;
    out.push(m);

    out.push(Message::new(
        id(5),
        mock::ME,
        0,
        at(9, 40),
        Body::Blocks(vec![para(vec![text("Will do after standup.")])]),
    ));

    out.push(Message::new(id(6), "aiko", 0, at(9, 52), Body::Deleted));

    let mut m = Message::new(
        id(7),
        "noah",
        0,
        at(10, 4),
        Body::Blocks(vec![para(vec![text(
            "The high-contrast ring is 3 px; I checked it yesterday.",
        )])]),
    );
    m.reply_to = Some(id(3));
    out.push(m);

    out.push(Message::new(
        id(8),
        "mei",
        0,
        at(10, 6),
        Body::System("pinned a message.".into()),
    ));

    let mut m = Message::new(
        id(9),
        "mateo",
        0,
        at(10, 30),
        Body::Blocks(vec![para(vec![text("The spec, with the measurements:")])]),
    );
    m.attachments = vec![Attachment::File {
        name: "rail-spec.pdf".into(),
        bytes: 2_516_582,
    }];
    m.reactions = vec![Reaction {
        emoji: "🎉",
        by: vec!["mei"],
    }];
    out.push(m);

    let mut m = Message::new(
        id(10),
        "mei",
        0,
        at(10, 42),
        Body::Blocks(vec![para(vec![
            Inline::Mention(mock::ME),
            text(" thanks! Merging after lunch."),
        ])]),
    );
    m.reactions = vec![Reaction {
        emoji: "❤️",
        by: vec!["priya", "mateo"],
    }];
    out.push(m);

    (out, id(9))
}

/// `"2.4 MB"`.
#[must_use]
pub fn size_text(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{:.1} MB", b / KB / KB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_labels_count_back_from_today() {
        assert_eq!(day_label(0), "Today");
        assert_eq!(day_label(1), "Yesterday");
        assert_eq!(day_label(2), "Tuesday");
        assert_eq!(day_label(6), "Friday");
        assert_eq!(day_label(7), "Thursday, November 26");
        assert_eq!(day_label(33), "Saturday, October 31");
    }

    #[test]
    fn rows_have_day_dividers_and_the_new_messages_divider() {
        let log = Log::mock(Conversation::Channel("design"));
        assert_eq!(log.entries[0], Entry::Day(FILLER_DAYS));
        let days = log
            .entries
            .iter()
            .filter(|e| matches!(e, Entry::Day(_)))
            .count();
        assert_eq!(
            days,
            FILLER_DAYS as usize + 1,
            "one per day, today included"
        );
        let new = log.entries.iter().position(|e| *e == Entry::New).unwrap();
        let first_unread = log.message_at(new + 1).unwrap();
        assert_eq!(Some(first_unread.id), log.unread_from);
        assert_eq!(first_unread.author, "mateo");
    }

    #[test]
    fn runs_by_one_author_group_until_a_gap() {
        let log = Log::mock(Conversation::Channel("design"));
        let at = |id| log.position_of(id).unwrap();
        let first = log.messages.len() as u32 - 11;
        assert!(
            log.starts_group(at(first + 1)),
            "Mei after a system message"
        );
        assert!(
            !log.starts_group(at(first + 2)),
            "Mei again, a minute later"
        );
        assert!(log.starts_group(at(first + 7)), "a reply starts a run");
    }

    #[test]
    fn showcase_has_one_of_everything() {
        let log = Log::mock(Conversation::Channel("design"));
        let any = |f: &dyn Fn(&Message) -> bool| log.messages.iter().any(f);
        assert!(any(&|m| m.is_system()));
        assert!(any(&|m| m.is_deleted()));
        assert!(any(&|m| m.edited));
        assert!(any(&|m| m.reply_to.is_some()));
        assert!(any(&|m| m.thread.is_some()));
        assert!(any(&|m| m.unfurl.is_some()));
        assert!(any(&|m| m.mentions(mock::ME)));
        assert!(any(&|m| matches!(
            &m.body,
            Body::Blocks(b) if b.iter().any(|b| matches!(b, Block::Code { .. }))
        )));
        assert!(any(&|m| m
            .attachments
            .iter()
            .any(|a| matches!(a, Attachment::Image { .. }))));
        assert!(any(&|m| m
            .attachments
            .iter()
            .any(|a| matches!(a, Attachment::File { .. }))));
    }

    #[test]
    fn reactions_toggle() {
        let mut log = Log::mock(Conversation::Channel("design"));
        let id = log.messages.last().unwrap().id;
        let m = log.message_mut(id).unwrap();
        m.toggle_reaction("❤️", mock::ME);
        assert_eq!(m.reactions[0].by.len(), 3);
        m.toggle_reaction("❤️", mock::ME);
        assert_eq!(m.reactions[0].by.len(), 2);
        m.toggle_reaction("👀", mock::ME);
        assert_eq!(m.reactions.len(), 2);
        m.toggle_reaction("👀", mock::ME);
        assert_eq!(m.reactions.len(), 1, "the last one out removes it");
    }

    #[test]
    fn sending_adds_a_row() {
        let mut log = Log::mock(Conversation::Channel("design"));
        let rows = log.entries.len();
        let id = log.send(
            vec![para(vec![text("Hi")])],
            Vec::new(),
            None,
            Delivery::Sent,
        );
        assert_eq!(log.entries.len(), rows + 1);
        assert_eq!(log.last_own(), Some(id));
        assert_eq!(log.message(id).unwrap().minute, NOW);
    }

    #[test]
    fn threads_open_with_their_replies() {
        let log = Log::mock(Conversation::Channel("design"));
        let root = log
            .messages
            .iter()
            .find(|m| m.thread.as_ref().is_some_and(|t| t.replies == 12))
            .unwrap();
        let thread = Log::thread(Parent::Channel("design"), root);
        assert_eq!(
            thread.conversation,
            Conversation::Thread(Parent::Channel("design"), root.id)
        );
        assert_eq!(thread.replies(), 12);
        assert_eq!(thread.root().unwrap().plain_text(), root.plain_text());
        assert!(thread.root().unwrap().thread.is_none());
        assert_eq!(
            &thread.entries[..3],
            &[Entry::Day(0), Entry::Message(0), Entry::Replies]
        );
        let last = thread.messages.last().unwrap();
        assert_eq!(last.minute, NOW - 3, "the last reply 3 minutes ago");
        assert!(
            log.messages.iter().filter(|m| m.thread.is_some()).count() > 5,
            "filler has threads"
        );

        let post = Log::post("post-search-speed");
        assert_eq!(post.replies(), 23);
        assert_eq!(post.root().unwrap().reactions[0].by.len(), 41);
        assert_eq!(
            post.conversation.title(),
            "Search as you type in big workspaces"
        );

        let mut log = log;
        let id = log.messages[0].id;
        log.replied(id);
        assert_eq!(
            log.messages[0].thread.as_ref().unwrap().replies,
            1,
            "a first reply starts a thread"
        );
    }

    #[test]
    fn typing_reads_naturally() {
        assert_eq!(typing_text(&[]), None);
        assert_eq!(typing_text(&["mei"]).unwrap(), "Mei Chen is typing…");
        assert_eq!(
            typing_text(&["mateo", "elena"]).unwrap(),
            "Mateo and Elena are typing…"
        );
        assert_eq!(
            typing_text(&["sofia", "yusuf", "kwame"]).unwrap(),
            "Several people are typing…"
        );
        assert_eq!(size_text(2_516_582), "2.4 MB");
        assert_eq!(size_text(2048), "2 KB");
    }
}
