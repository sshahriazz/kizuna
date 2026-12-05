//! A real channel's messages and composer (slices 6.1, 6.2), from the
//! session's message and people stores
//! ([`kizuna_session::Session::messages`],
//! [`kizuna_session::Session::people`]); nothing here is made up.
//!
//! - **The list** (the kit's virtual list, "Messages in #general"): the
//!   channel's history, in its order, a window of it at a time
//!   ([`kizuna_session::Window`]). Each row shows the author (display
//!   name, else @username, else "Someone" until their name arrives), the
//!   local time and the text, and is read "Mei Chen, 10:42: Hello". A
//!   system message reads muted ("Ada joined #general."), and so does one
//!   that can't be read any more ("This message can't be shown."). Days
//!   are divided: "Today", "Yesterday", the weekday within the week, then
//!   the date.
//! - **History:** scrolling up loads older pages; what shows stays put as
//!   they arrive above it. While there is more, the top row says older
//!   messages are loading (or, failed, why, with **Try again** above the
//!   list); at the channel's first message it says "This is the start of
//!   #general." Far up, the newest end is let go and loads again on the
//!   way down. Until the first page arrives the list shows placeholders;
//!   if it fails, why, with **Try again**. "No messages yet" (with
//!   **Invite people**) only for a channel that has none.
//! - **Jump to present:** scrolled away from the newest (or the newest not
//!   loaded), the list's pill goes back (a tab stop); messages that arrive
//!   meanwhile are counted on it and heard politely ("3 new messages in
//!   #general").
//! - **Arrivals:** your own messages appear at once; others' rise in, and
//!   screen readers hear them politely: one ("Mei Chen: Hello"), or how
//!   many arrived together, never each of a burst. They are heard once
//!   their author's name is known.
//! - **Sending, optimistic (slice 6.3; as the sample workspaces' §7.3):**
//!   your message shows at the bottom at once, muted, "Sending…" under it
//!   ("Queued: sends when you're back online" while offline or
//!   reconnecting); read "…, sending". The server's answer makes it the
//!   real message in its place, and it fades solid (at once with reduced
//!   motion). Refused: it stays, solid, with "Couldn't send.", why, and
//!   **Retry** and **Delete** under it (read "…, couldn't send: why");
//!   screen readers hear "Your message couldn't be sent. Retry from its
//!   actions." once. From the keyboard, Enter (or the context-menu key) on
//!   it in the list opens its actions: **Retry sending** (the same
//!   idempotency key, so a send that did reach the server comes back as
//!   that message, never twice) and **Delete draft** (gone, never sent).
//! - **The composer** (plain text), for channels the person can post in;
//!   otherwise the read-only notice. "Message #general"; Enter sends and
//!   Shift-Enter starts a new line. Sending clears it at once and the list
//!   goes to the newest, so you can keep writing and sending while earlier
//!   messages are on their way. Refused before it goes (empty, too long,
//!   not allowed to post): the text stays, with the reason under it, until
//!   the next edit.
//! - Each channel keeps its own list and composer while the app runs, so
//!   text written in one channel stays there.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use chrono::{Datelike as _, NaiveDate};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, WeakEntity, Window, div, point, prelude::FluentBuilder, px,
};
use kizuna_feature_messaging::MessageActions;
use kizuna_session::{
    BackendError, Channel, ChatMessage, Delivery, MessageKind, Outgoing, Page, SessionEvent,
};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::form::field_frame;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::motion;
use kizuna_ui_kit::overlay::{Kind, Slot};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::status::{labelled_divider, loading, skeleton, spinner};
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::{PENDING_OPACITY, layout, space};
use kizuna_ui_kit::virtual_list::{Row, VirtualList, VirtualListEvent};
use kizuna_ui_kit::{ActiveTheme, OpenContextMenu, TextEditor, TextEditorEvent, Theme, a11y};

use super::ShellView;

/// Avatar size and the gap after it (as the sample workspaces' messages).
const AVATAR: f32 = 36.0;
const AVATAR_GAP: f32 = space::S3;
/// The most of a message read out when it arrives (characters).
const SPOKEN_MAX: usize = 200;
/// What shows for a message whose key is gone.
pub(super) const UNREADABLE: &str = "This message can't be shown.";
/// How long a message you sent takes to go solid once the server has it
/// (§7.3: `duration-base`, as in the sample workspaces).
const ACK_FADE: std::time::Duration = motion::BASE;
/// The message list's key context (its Enter: a message's actions).
const LIST: &str = "MessageList";

/// One row of a channel's list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Entry {
    /// Above the first loaded message: the channel's start, or older
    /// messages loading. Keyed by that message, so a page loaded above
    /// replaces it (and what shows below stays put).
    Top { start: bool, first: Option<String> },
    /// A day's first message (by id) follows.
    Day { date: NaiveDate, first: String },
    /// A message, by id.
    Message(String),
    /// A message of yours the server doesn't have yet (on its way, or
    /// failed), by local id; after the messages, in the order written.
    Pending(String),
}

/// A list's rows, shared with the function that draws them.
#[derive(Default)]
struct Rows {
    entries: Vec<Entry>,
    /// Each loaded message's place in the window, by id.
    index: HashMap<String, usize>,
    /// Rows of the channel above the loaded ones (an estimate: messages).
    before: usize,
    /// Your messages the server just took, by id, and when: they ease
    /// from [`PENDING_OPACITY`] to solid.
    acked: HashMap<String, Instant>,
}

/// One channel's list and composer.
pub(super) struct ChannelPane {
    list: Entity<VirtualList>,
    rows: Rc<RefCell<Rows>>,
    /// Messages pushed while away from the newest, as last counted.
    unseen: usize,
    /// Going back to the newest: the list starts again from it once it's
    /// loaded.
    jumping: bool,
    composer: Entity<TextEditor>,
    send_button: FocusHandle,
    /// Try again (a page that failed).
    retry: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// What shows in a channel's message area.
pub(super) enum Shown {
    /// The first page is on its way.
    Loading(AnyElement),
    /// The first page failed: why, with Try again (its focus).
    Failed(AnyElement, FocusHandle),
    /// The channel has no messages.
    Empty,
    /// The list, and its focus (F6's Messages region).
    List(AnyElement, FocusHandle),
}

/// What the shell keeps about real channels' messages (in memory).
#[derive(Default)]
pub(super) struct ServerMessages {
    /// By channel id.
    panes: HashMap<String, ChannelPane>,
    /// What screen readers last heard about arrivals, and its count.
    heard: Option<(SharedString, usize)>,
    /// Others' messages in the open channel, waiting for their authors'
    /// names before they are announced: (channel, message id).
    waiting: Vec<(String, String)>,
    /// A message's actions (Enter on it, or a right click): a failed one
    /// of yours' Retry sending and Delete draft.
    menu: Slot<ContextMenu>,
}

/// "10:42", local time.
pub(super) fn clock(ms: i64) -> String {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// The local day of `ms`.
fn local_date(ms: i64) -> NaiveDate {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or(NaiveDate::MIN, |t| t.date_naive())
}

/// A day divider's words for `date` seen on `today`: "Today",
/// "Yesterday", "Monday", "Wednesday, November 18", "Friday, March 7,
/// 2025".
pub(super) fn day_label(date: NaiveDate, today: NaiveDate) -> String {
    kizuna_ui_kit::status::day_label(
        (today - date).num_days(),
        &date.format("%A").to_string(),
        &date.format("%B").to_string(),
        date.day(),
        (date.year() != today.year()).then_some(date.year()),
    )
}

/// "Ada joined #general."
fn joined(name: &str, channel: &str) -> String {
    format!("{name} joined #{channel}.")
}

/// What a row is read as: "Mei Chen, 10:42: Hello"; "Ada joined
/// #general., 10:40".
fn row_label(name: &str, time: &str, kind: &MessageKind, channel: &str) -> String {
    match kind {
        MessageKind::Text(text) => format!("{name}, {time}: {text}"),
        MessageKind::Joined => format!("{}, {time}", joined(name, channel)),
        MessageKind::Unreadable => format!("{name}, {time}: {UNREADABLE}"),
    }
}

/// What a row of yours on its way adds to what it is read as: ", sending",
/// ", queued", ", couldn't send: why".
fn delivery_label(delivery: &Delivery) -> String {
    match delivery {
        Delivery::Sending => ", sending".to_owned(),
        Delivery::Queued => ", queued".to_owned(),
        Delivery::Failed(e) => format!(", couldn't send: {}", failure(e)),
    }
}

/// Why a message of yours couldn't be sent, under it.
fn failure(e: &BackendError) -> String {
    match e {
        BackendError::RateLimited { .. } => "Too many messages at once.".to_owned(),
        BackendError::Server(why) => why.clone(),
    }
}

/// How solid a message you sent is drawn `since` the server took it (at
/// `now`), and whether it is still easing: [`PENDING_OPACITY`] to solid
/// over [`ACK_FADE`] (§7.3).
fn solidity(since: Option<Instant>, now: Instant) -> (f32, bool) {
    let Some(since) = since else {
        return (1.0, false);
    };
    let t = now.saturating_duration_since(since).as_secs_f32() / ACK_FADE.as_secs_f32();
    if t >= 1.0 {
        (1.0, false)
    } else {
        let eased = motion::EASE_STANDARD.at(t);
        (PENDING_OPACITY + (1.0 - PENDING_OPACITY) * eased, true)
    }
}

/// What a refused send says under the composer.
fn refusal(e: &BackendError) -> String {
    match e {
        BackendError::RateLimited { retry_after } => {
            let secs = kizuna_session::seconds(*retry_after);
            let unit = if secs == 1 { "second" } else { "seconds" };
            format!("Slow down. You can send again in {secs} {unit}.")
        }
        BackendError::Server(why) => why.clone(),
    }
}

/// At most [`SPOKEN_MAX`] characters of `text`, on one line.
fn spoken(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > SPOKEN_MAX {
        let cut: String = line.chars().take(SPOKEN_MAX).collect();
        format!("{cut}…")
    } else {
        line
    }
}

/// "1 new message in #general", "3 new messages in #general".
fn new_messages(n: usize, channel: &str) -> String {
    if n == 1 {
        format!("1 new message in #{channel}")
    } else {
        format!("{n} new messages in #{channel}")
    }
}

/// The rows for a window's messages: the top row, then each message, a
/// day's first after its divider; then yours on their way (`pending`:
/// local id and when written), in the order written.
fn entries(messages: &[ChatMessage], pending: &[(String, i64)], more_before: bool) -> Vec<Entry> {
    let mut out = Vec::with_capacity(messages.len() + pending.len() + 8);
    out.push(Entry::Top {
        start: !more_before,
        first: messages.first().map(|m| m.id.clone()),
    });
    let mut day = None;
    let rows = messages
        .iter()
        .map(|m| (Entry::Message(m.id.clone()), &m.id, m.created_at_ms))
        .chain(
            pending
                .iter()
                .map(|(id, at)| (Entry::Pending(id.clone()), id, *at)),
        );
    for (entry, id, at) in rows {
        let date = local_date(at);
        // Yours on their way are written now: never a day before the last
        // message's (a clock behind the server's).
        let new_day = match &entry {
            Entry::Pending(_) => day.is_none_or(|d| date > d),
            _ => day != Some(date),
        };
        if new_day {
            day = Some(date);
            out.push(Entry::Day {
                date,
                first: id.clone(),
            });
        }
        out.push(entry);
    }
    out
}

/// How the list's rows become `new`: runs of `(at, removed, added)`, left
/// to right, `at` counted in the list as it is when the run applies
/// (earlier runs done). `None`: nothing in common, or out of order (start
/// again).
fn diff(old: &[Entry], new: &[Entry]) -> Option<Vec<(usize, usize, usize)>> {
    let old_keys: HashSet<&Entry> = old.iter().collect();
    let new_keys: HashSet<&Entry> = new.iter().collect();
    if !old.is_empty() && !new.is_empty() && !old.iter().any(|e| new_keys.contains(e)) {
        return None;
    }
    let (mut i, mut j) = (0, 0);
    let mut runs = Vec::new();
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            i += 1;
            j += 1;
            continue;
        }
        let at = j;
        let (mut removed, mut added) = (0, 0);
        loop {
            if i < old.len() && !new_keys.contains(&old[i]) {
                i += 1;
                removed += 1;
            } else if j < new.len() && !old_keys.contains(&new[j]) {
                j += 1;
                added += 1;
            } else {
                break;
            }
        }
        if removed == 0 && added == 0 {
            return None;
        }
        runs.push((at, removed, added));
    }
    Some(runs)
}

/// Row `position` of `channel`'s list, drawn from the stores (`view`: the
/// shell, for a failed message's Retry and Delete).
fn draw_row(
    rows: &Rows,
    channel: &str,
    channel_name: &str,
    position: usize,
    view: &WeakEntity<ShellView>,
    window: &mut Window,
    cx: &App,
) -> Row {
    let empty = || Row {
        label: SharedString::default(),
        element: div().into_any_element(),
        space_before: 0.0,
    };
    let Some(entry) = position
        .checked_sub(rows.before)
        .and_then(|ix| rows.entries.get(ix))
    else {
        return empty();
    };
    let Some(session) = kizuna_session::session(cx) else {
        return empty();
    };
    let session = session.read(cx);
    let theme = cx.theme();
    match entry {
        Entry::Top { start: true, .. } => {
            let words = format!("This is the start of #{channel_name}.");
            Row {
                label: words.clone().into(),
                element: div()
                    .debug_selector(|| "server-channel-start".into())
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S4))
                    .pt(px(space::S6))
                    .pb(px(space::S2))
                    .child(icon::icon(Icon::Hash, theme.colors.text_muted))
                    .child(text::strong(words, theme))
                    .into_any_element(),
                space_before: 0.0,
            }
        }
        Entry::Top { start: false, .. } => {
            let failed = session
                .messages()
                .window(channel)
                .and_then(|w| w.error())
                .is_some_and(|(page, _)| page == Page::Older);
            let words = if failed {
                "Older messages couldn't load."
            } else {
                "Loading older messages…"
            };
            Row {
                label: words.into(),
                element: div()
                    .debug_selector(|| "server-older".into())
                    .flex()
                    .justify_center()
                    .items_center()
                    .gap(px(space::S2))
                    .py(px(space::S4))
                    .when(!failed, |d| d.child(spinner(16.0)))
                    .child(text::caption(words, theme))
                    .into_any_element(),
                space_before: 0.0,
            }
        }
        Entry::Day { date, .. } => {
            let today = chrono::Local::now().date_naive();
            let label = day_label(*date, today);
            Row {
                label: label.clone().into(),
                element: div()
                    .px(px(space::S4))
                    .pt(px(space::S4))
                    .pb(px(space::S1))
                    .child(labelled_divider(("server-day", position), label, theme))
                    .into_any_element(),
                space_before: 0.0,
            }
        }
        Entry::Message(id) => {
            let all = session.messages().get(channel);
            let Some(m) = rows
                .index
                .get(id)
                .and_then(|ix| all.get(*ix))
                .filter(|m| m.id == *id)
            else {
                return empty();
            };
            let now = cx.background_executor().now();
            let (opacity, easing) = solidity(rows.acked.get(id).copied(), now);
            if easing {
                window.request_animation_frame();
            }
            let mut row = message_row(
                m,
                &session.people().name(&m.author_id),
                channel_name,
                position,
                theme,
            );
            if opacity < 1.0 {
                row.element = div().opacity(opacity).child(row.element).into_any_element();
            }
            row
        }
        Entry::Pending(local) => {
            let Some(o) = session.messages().outgoing_message(local) else {
                return empty();
            };
            let offline = matches!(
                screen::state(cx),
                ScreenState::Offline | ScreenState::Reconnecting
            );
            pending_row(
                o,
                &session.people().name(&o.author),
                position,
                offline,
                view,
                theme,
            )
        }
    }
}

/// A text message on `line`: the avatar, then the name (found in tests by
/// `selector`), the time and the text.
#[allow(clippy::too_many_arguments)]
fn text_line(
    line: gpui::Div,
    author: &str,
    name: &str,
    time: &str,
    body: &str,
    position: usize,
    selector: String,
    theme: &Theme,
) -> gpui::Div {
    line.child(
        div().flex_none().child(
            avatar(
                ("server-avatar", position),
                author.to_owned(),
                name.to_owned(),
                AVATAR,
            )
            .decorative(),
        ),
    )
    .child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(space::S2))
                    .child(
                        text::strong(name.to_owned(), theme)
                            .debug_selector(move || selector.clone()),
                    )
                    .child(text::caption(time.to_owned(), theme)),
            )
            .child(div().min_w_0().child(body.to_owned())),
    )
}

/// A message of yours the server doesn't have yet: muted while on its way
/// ("Sending…", or queued while offline), solid with why, Retry and Delete
/// once it failed.
fn pending_row(
    o: &Outgoing,
    name: &str,
    position: usize,
    offline: bool,
    view: &WeakEntity<ShellView>,
    theme: &Theme,
) -> Row {
    let time = clock(o.written_at_ms);
    let label = format!(
        "{}{}",
        row_label(name, &time, &MessageKind::Text(o.text.clone()), ""),
        delivery_label(&o.delivery)
    );
    let local = SharedString::from(o.local_id.clone());
    let tag = |what: &'static str| {
        let local = local.clone();
        move || format!("server-{what}-{local}")
    };
    let note: Option<AnyElement> = match &o.delivery {
        Delivery::Queued if offline => Some(
            text::toned(
                "Queued: sends when you're back online",
                Tone::Warning,
                Some(Icon::Clock),
                theme,
            )
            .debug_selector(tag("queued"))
            .into_any_element(),
        ),
        Delivery::Sending | Delivery::Queued => Some(
            div()
                .debug_selector(tag("sending"))
                .child(text::caption("Sending…", theme))
                .into_any_element(),
        ),
        Delivery::Failed(e) => {
            let (retry, discard) = (view.clone(), view.clone());
            let (again, gone) = (local.clone(), local.clone());
            Some(
                text::toned(
                    format!("Couldn't send. {}", failure(e)),
                    Tone::Danger,
                    Some(Icon::CircleAlert),
                    theme,
                )
                .debug_selector(tag("failed"))
                .flex_wrap()
                .child(
                    // Actions, so buttons to screen readers, drawn as
                    // inline links in the line that says it failed (also in
                    // its actions: Enter on the row).
                    link(("server-retry", position), "Retry sending")
                        .role(Role::Button)
                        .debug_selector(tag("retry"))
                        .on_click(move |_, _, cx| {
                            let _ = retry.update(cx, |v, cx| v.retry_server_message(&again, cx));
                        })
                        .child("Retry"),
                )
                .child(
                    link(("server-discard", position), "Delete draft")
                        .role(Role::Button)
                        .debug_selector(tag("delete"))
                        .on_click(move |_, _, cx| {
                            let _ = discard.update(cx, |v, cx| v.discard_server_message(&gone, cx));
                        })
                        .child("Delete"),
                )
                .into_any_element(),
            )
        }
    };
    let failed = matches!(o.delivery, Delivery::Failed(_));
    let line = text_line(
        div()
            .debug_selector(tag("pending"))
            .flex()
            .gap(px(AVATAR_GAP))
            .px(px(space::S4))
            .py(px(space::S1)),
        &o.author,
        name,
        &time,
        &o.text,
        position,
        format!("server-author-{local}"),
        theme,
    );
    let element = div()
        .flex()
        .flex_col()
        .child(line.when(!failed, |d| d.opacity(PENDING_OPACITY)))
        .children(note.map(|note| {
            // In line with the text, under it.
            div()
                .pl(px(space::S4 + AVATAR + AVATAR_GAP))
                .pr(px(space::S4))
                .pb(px(space::S1))
                .child(note)
        }));
    Row {
        label: label.into(),
        element: element.into_any_element(),
        space_before: space::S2,
    }
}

/// A message's row.
fn message_row(
    m: &ChatMessage,
    name: &str,
    channel_name: &str,
    position: usize,
    theme: &Theme,
) -> Row {
    let c = theme.colors;
    let time = clock(m.created_at_ms);
    let label = row_label(name, &time, &m.kind, channel_name);
    let seq = m.seq;
    let line = div()
        .debug_selector(move || format!("server-message-{seq}"))
        .flex()
        .gap(px(AVATAR_GAP))
        .px(px(space::S4))
        .py(px(space::S1));
    // A system message, or one that can't be read: muted, on one line.
    let muted = |line: gpui::Div, words: String| {
        line.child(
            div()
                .flex_none()
                .w(px(AVATAR))
                .flex()
                .justify_center()
                .child(icon::icon(Icon::Info, c.text_muted)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(space::S1))
                .child(text::secondary(words, theme))
                .child(text::caption(time.clone(), theme)),
        )
    };
    let element = match &m.kind {
        MessageKind::Text(body) => text_line(
            line,
            &m.author_id,
            name,
            &time,
            body,
            position,
            format!("server-author-{seq}"),
            theme,
        ),
        MessageKind::Joined => muted(line, joined(name, channel_name)),
        MessageKind::Unreadable => muted(line, format!("{name}: {UNREADABLE}"))
            .debug_selector(move || format!("server-unreadable-{seq}")),
    };
    Row {
        label: label.into(),
        element: element.into_any_element(),
        space_before: space::S2,
    }
}

/// A channel's window, as the list counts it: its rows and how many
/// messages are unloaded either side.
struct Snapshot {
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
    before: usize,
    after: usize,
    loaded: bool,
    at_latest: bool,
    unseen: usize,
}

fn snapshot(channel: &str, cx: &App) -> Snapshot {
    let empty = Snapshot {
        entries: Vec::new(),
        index: HashMap::new(),
        before: 0,
        after: 0,
        loaded: false,
        at_latest: true,
        unseen: 0,
    };
    let Some(session) = kizuna_session::session(cx) else {
        return empty;
    };
    let store = session.read(cx).messages();
    let Some(w) = store.window(channel) else {
        return empty;
    };
    if !w.is_loaded() {
        return Snapshot {
            at_latest: w.at_latest(),
            ..empty
        };
    }
    let all = w.messages();
    let first = all.first().map_or(0, |m| m.seq);
    let last = all.last().map_or(0, |m| m.seq);
    let to_usize = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
    // Yours on their way go after the newest: shown while it is loaded.
    let pending: Vec<(String, i64)> = if w.at_latest() {
        store
            .outgoing(channel)
            .map(|o| (o.local_id.clone(), o.written_at_ms))
            .collect()
    } else {
        Vec::new()
    };
    Snapshot {
        entries: entries(all, &pending, w.more_before()),
        index: all
            .iter()
            .enumerate()
            .map(|(ix, m)| (m.id.clone(), ix))
            .collect(),
        before: if w.more_before() {
            to_usize(first.saturating_sub(1)).max(1)
        } else {
            0
        },
        after: if w.at_latest() {
            0
        } else {
            to_usize(w.last_seq().saturating_sub(last)).max(1)
        },
        loaded: true,
        at_latest: w.at_latest(),
        unseen: w.unseen(),
    }
}

impl ShellView {
    /// `channel`'s pane, made the first time it shows.
    fn channel_pane(&mut self, channel: &Channel, cx: &mut Context<Self>) -> &mut ChannelPane {
        if !self.server_messages.panes.contains_key(&channel.id) {
            let pane = Self::new_channel_pane(channel, cx);
            self.server_messages.panes.insert(channel.id.clone(), pane);
        }
        self.server_messages
            .panes
            .get_mut(&channel.id)
            .expect("just made")
    }

    fn new_channel_pane(channel: &Channel, cx: &mut Context<Self>) -> ChannelPane {
        let now = snapshot(&channel.id, cx);
        let rows = Rc::new(RefCell::new(Rows {
            entries: now.entries,
            index: now.index,
            before: now.before,
            acked: HashMap::new(),
        }));
        let loaded = rows.borrow().entries.len();
        let (id, name) = (channel.id.clone(), channel.name.clone());
        let drawn = rows.clone();
        let view = cx.weak_entity();
        let list = cx.new(|cx| {
            let mut list = VirtualList::new(
                format!("Messages in #{name}"),
                now.before + loaded,
                loaded,
                move |position, window, cx: &mut App| {
                    draw_row(&drawn.borrow(), &id, &name, position, &view, window, cx)
                },
                cx,
            );
            list.set_unloaded(now.before, now.after, cx);
            list
        });
        let id = channel.id.clone();
        let wants = cx.subscribe(&list, move |view, _, e: &VirtualListEvent, cx| {
            view.list_wants(&id, *e, cx);
        });
        let named = format!("Message #{}", channel.name);
        let composer = cx.new(|cx| {
            TextEditor::multi_line(named.clone(), cx)
                .frameless()
                .min_lines(1.0)
                .max_height(0.4)
                .placeholder(named)
                .submit_on_enter(true)
        });
        let (workspace, id) = (channel.workspace_id.clone(), channel.id.clone());
        let typed = cx.subscribe(&composer, move |view, composer, e: &TextEditorEvent, cx| {
            match e {
                TextEditorEvent::Submit => view.send_server_message(&workspace, &id, cx),
                // A refusal stands until the text changes.
                TextEditorEvent::Changed => composer.update(cx, |t, cx| t.set_error(None, cx)),
            }
        });
        ChannelPane {
            list,
            rows,
            unseen: now.unseen,
            jumping: false,
            composer,
            send_button: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            _subscriptions: vec![wants, typed],
        }
    }

    /// The list near its oldest or newest loaded row, or Jump to present
    /// with the newest not loaded.
    fn list_wants(&mut self, channel: &str, e: VirtualListEvent, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        match e {
            VirtualListEvent::NeedOlder => {
                // Failed: only Try again asks again.
                let failed = session
                    .read(cx)
                    .messages()
                    .window(channel)
                    .and_then(|w| w.error())
                    .is_some_and(|(page, _)| page == Page::Older);
                if !failed {
                    session.update(cx, |s, cx| s.load_older(channel, cx));
                }
            }
            VirtualListEvent::NeedNewer => {
                session.update(cx, |s, cx| s.load_newer(channel, cx));
            }
            VirtualListEvent::NeedLatest => self.jump_to_present(channel, cx),
        }
    }

    /// Back to `channel`'s newest messages: loaded again if need be, then
    /// the list starts from them.
    fn jump_to_present(&mut self, channel: &str, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        if session.update(cx, |s, cx| s.jump_to_present(channel, cx))
            && let Some(pane) = self.server_messages.panes.get_mut(channel)
        {
            pane.jumping = true;
        }
    }

    /// Try again: the page that failed.
    fn retry_history(&mut self, channel: &str, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let failed = session
            .read(cx)
            .messages()
            .window(channel)
            .and_then(|w| w.error())
            .map(|(page, _)| page);
        match failed {
            Some(Page::Older) => {
                session.update(cx, |s, cx| s.load_older(channel, cx));
            }
            Some(Page::Newer) => {
                session.update(cx, |s, cx| s.load_newer(channel, cx));
            }
            Some(Page::Latest) | None => self.jump_to_present(channel, cx),
        }
        cx.notify();
    }

    /// The composer's focus in `channel` (made if need be), to open the
    /// channel into it.
    pub(super) fn server_composer_focus(
        &mut self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> FocusHandle {
        let composer = self.channel_pane(channel, cx).composer.clone();
        composer.read(cx).focus_handle().clone()
    }

    /// Sends what `channel`'s composer holds (Enter, or Send): it shows at
    /// once, on its way, and the composer is cleared for the next one.
    /// Refused before it goes: the text stays, with why.
    fn send_server_message(&mut self, workspace: &str, channel: &str, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let Some(pane) = self.server_messages.panes.get(channel) else {
            return;
        };
        let composer = pane.composer.clone();
        let text = composer.read(cx).editor().plain_text();
        if text.trim().is_empty() {
            return;
        }
        match session.update(cx, |s, cx| s.send_message(workspace, channel, &text, cx)) {
            Ok(_) => {
                composer.update(cx, |t, cx| {
                    t.set_error(None, cx);
                    t.update_editor(cx, kizuna_rich_text::Editor::clear);
                });
                // Written far up: back to the newest, where it shows.
                self.jump_to_present(channel, cx);
            }
            Err(e) => composer.update(cx, |t, cx| t.set_error(Some(refusal(&e).into()), cx)),
        }
        cx.notify();
    }

    /// Retry: your failed message `local` goes again (the same
    /// idempotency key).
    pub(super) fn retry_server_message(&mut self, local: &str, cx: &mut Context<Self>) {
        if let Some(session) = kizuna_session::session(cx) {
            session.update(cx, |s, cx| s.retry_message(local, cx));
        }
    }

    /// Delete draft: your failed message `local` goes, never sent.
    pub(super) fn discard_server_message(&mut self, local: &str, cx: &mut Context<Self>) {
        if let Some(session) = kizuna_session::session(cx) {
            session.update(cx, |s, cx| s.discard_message(local, cx));
        }
    }

    /// The message of yours that failed, at the active row of `channel`'s
    /// list (its local id).
    fn active_failed(&self, channel: &str, cx: &App) -> Option<String> {
        let pane = self.server_messages.panes.get(channel)?;
        let position = pane.list.read(cx).active()?;
        let rows = pane.rows.borrow();
        let Entry::Pending(local) = rows.entries.get(position.checked_sub(rows.before)?)? else {
            return None;
        };
        let session = kizuna_session::session(cx)?;
        let failed = session
            .read(cx)
            .messages()
            .outgoing_message(local)
            .is_some_and(|o| matches!(o.delivery, Delivery::Failed(_)));
        failed.then(|| local.clone())
    }

    /// Where a message's actions open: by the active row of `channel`'s
    /// list.
    fn menu_point(&self, channel: &str, cx: &App) -> Point<Pixels> {
        self.server_messages
            .panes
            .get(channel)
            .and_then(|p| p.list.read(cx).active_bounds())
            .map_or(point(px(200.0), px(200.0)), |b| {
                point(b.right() - px(240.0), b.top() + px(space::S2))
            })
    }

    /// The actions of the active message in `channel` (Enter, or the
    /// context-menu key): for one of yours that failed, Retry sending and
    /// Delete draft (as the sample workspaces' "Couldn't send" group).
    /// False if it has none (the key goes on: Jump to present, Try again).
    fn open_message_actions(
        &mut self,
        channel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(local) = self.active_failed(channel, cx) else {
            return false;
        };
        let at = self.menu_point(channel, cx);
        let items = vec![
            MenuItem::new("retry", "Retry sending").group("Couldn't send"),
            MenuItem::new("delete", "Delete draft")
                .group("Couldn't send")
                .danger(),
        ];
        let menu = self.server_messages.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.server_messages.menu,
            move |window, cx| ContextMenu::new("Message actions", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |view, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(pick) = e;
            view.server_messages.menu.close(window, cx);
            match pick.as_ref() {
                "retry" => view.retry_server_message(&local, cx),
                "delete" => view.discard_server_message(&local, cx),
                _ => {}
            }
        });
        self.server_messages.menu.keep(picked);
        true
    }

    /// A message's actions, while open.
    pub(super) fn server_message_menu(&self) -> Option<AnyElement> {
        self.server_messages.menu.render()
    }

    /// The session's news about messages and people: the lists follow, and
    /// what arrives in the open channel is announced.
    pub(super) fn server_session_event(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Messages { channel, added } => self.window_changed(channel, added, cx),
            SessionEvent::Sent { channel, id, .. } => {
                // Taken by the server: it goes solid (§7.3).
                if !cx.reduce_motion()
                    && let Some(pane) = self.server_messages.panes.get(channel)
                {
                    let now = cx.background_executor().now();
                    let mut rows = pane.rows.borrow_mut();
                    rows.acked
                        .retain(|_, since| now.saturating_duration_since(*since) < ACK_FADE);
                    rows.acked.insert(id.clone(), now);
                    drop(rows);
                    pane.list.update(cx, |_, cx| cx.notify());
                }
            }
            SessionEvent::People => {
                for pane in self.server_messages.panes.values() {
                    pane.list.update(cx, |_, cx| cx.notify());
                }
                self.announce_arrivals(cx);
            }
            _ => {}
        }
    }

    /// `channel`'s window changed (`added`: messages that arrived live):
    /// its list follows, keeping what shows in place.
    fn window_changed(&mut self, channel: &str, added: &[String], cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let (gone, signed_out) = {
            let s = session.read(cx);
            (
                s.messages().window(channel).is_none(),
                s.people().me().is_none(),
            )
        };
        if gone && signed_out {
            // Signed out: made again when it next shows.
            if self.server_messages.panes.remove(channel).is_some() {
                cx.notify();
            }
            return;
        }
        let now = snapshot(channel, cx);
        let theirs: Vec<String> = {
            let s = session.read(cx);
            let me = s.people().me().map(|p| p.id.clone());
            let all = s.messages().get(channel);
            added
                .iter()
                .filter(|id| {
                    now.index
                        .get(*id)
                        .and_then(|ix| all.get(*ix))
                        .is_some_and(|m| me.as_deref() != Some(m.author_id.as_str()))
                })
                .cloned()
                .collect()
        };
        let open = self.open_server_channel_id(cx).as_deref() == Some(channel);
        let channel_name = self.open_server_channel_name(cx).unwrap_or_default();
        let Some(pane) = self.server_messages.panes.get_mut(channel) else {
            return;
        };
        let old = std::mem::take(&mut pane.rows.borrow_mut().entries);
        let runs = if pane.jumping && now.loaded && now.at_latest {
            None
        } else {
            diff(&old, &now.entries)
        };
        let len = now.entries.len();
        {
            let mut rows = pane.rows.borrow_mut();
            rows.entries = now.entries;
            rows.index = now.index;
            rows.before = now.before;
        }
        let unseen = now.unseen.saturating_sub(pane.unseen);
        pane.unseen = now.unseen;
        let live = !added.is_empty();
        let mine = live && theirs.is_empty();
        pane.list.update(cx, |list, cx| {
            let Some(runs) = runs else {
                list.reset(now.before, len, cx);
                return;
            };
            let last = runs.len().saturating_sub(1);
            for (n, (at, removed, added)) in runs.into_iter().enumerate() {
                if n == last && live && removed == 0 && at == list.loaded() && now.after == 0 {
                    // Arrived at the bottom: yours at once (and the list
                    // goes to them), others' rising in.
                    if mine {
                        list.push(added, cx);
                        list.jump_to_latest(cx);
                    } else {
                        list.arrive(added, cx);
                    }
                } else if removed > 0 && added > 0 {
                    // New rows first, then the old ones go: what shows
                    // stays in place.
                    list.splice(at..at, added, cx);
                    list.splice(at + added..at + added + removed, 0, cx);
                } else {
                    list.splice(at..at + removed, added, cx);
                }
            }
            list.set_unloaded(
                now.before,
                now.after
                    .saturating_sub(unseen)
                    .max(usize::from(now.after > 0)),
                cx,
            );
            if unseen > 0 && now.after > 0 {
                list.push(unseen, cx);
            }
        });
        if pane.jumping && now.loaded && now.at_latest {
            pane.jumping = false;
        }
        if open && !theirs.is_empty() {
            self.server_messages
                .waiting
                .extend(theirs.into_iter().map(|id| (channel.to_owned(), id)));
            self.announce_arrivals(cx);
        }
        if open && unseen > 0 {
            self.hear(new_messages(unseen, &channel_name), cx);
        }
        cx.notify();
    }

    /// Screen readers hear `words` (politely).
    fn hear(&mut self, words: String, cx: &mut Context<Self>) {
        let count = self
            .server_messages
            .heard
            .as_ref()
            .map_or(1, |(_, n)| n + 1);
        self.server_messages.heard = Some((words.into(), count));
        cx.notify();
    }

    /// Says what arrived, once every author's name is known (or won't be).
    fn announce_arrivals(&mut self, cx: &mut Context<Self>) {
        if self.server_messages.waiting.is_empty() {
            return;
        }
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let channel_name = self.open_server_channel_name(cx).unwrap_or_default();
        let words = {
            let s = session.read(cx);
            let found: Vec<_> = self
                .server_messages
                .waiting
                .iter()
                .filter_map(|(channel, id)| s.messages().get(channel).iter().find(|m| m.id == *id))
                .collect();
            if found.iter().any(|m| s.people().pending(&m.author_id)) {
                return;
            }
            match found.as_slice() {
                [] => None,
                [m] => {
                    let name = s.people().name(&m.author_id);
                    Some(match &m.kind {
                        MessageKind::Text(body) => format!("{name}: {}", spoken(body)),
                        MessageKind::Joined => joined(&name, &channel_name),
                        MessageKind::Unreadable => format!("{name}: {UNREADABLE}"),
                    })
                }
                many => Some(new_messages(many.len(), &channel_name)),
            }
        };
        self.server_messages.waiting.clear();
        if let Some(words) = words {
            self.hear(words, cx);
        }
    }

    /// What screen readers last heard about arrivals (tests).
    #[cfg(test)]
    pub(super) fn heard_arrivals(&self) -> Option<&str> {
        self.server_messages.heard.as_ref().map(|(w, _)| w.as_ref())
    }

    /// The open real channel's id and name, if one shows.
    fn open_server(&self, cx: &App) -> Option<(String, String)> {
        let workspace = self.server_workspace(cx)?;
        let list = kizuna_session::session(cx)?
            .read(cx)
            .channels()
            .get(&workspace.id)?
            .clone();
        let open = self.open_channel(&workspace, &list)?;
        Some((open.id.clone(), open.name.clone()))
    }

    fn open_server_channel_id(&self, cx: &App) -> Option<String> {
        self.open_server(cx).map(|(id, _)| id)
    }

    fn open_server_channel_name(&self, cx: &App) -> Option<String> {
        self.open_server(cx).map(|(_, name)| name)
    }

    /// What `channel`'s message area shows: placeholders while its first
    /// page loads, why it failed, nothing (no messages yet), or the list.
    pub(super) fn server_messages_shown(
        &mut self,
        channel: &Channel,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Shown {
        let window = kizuna_session::session(cx).and_then(|s| {
            let store = s.read(cx).messages();
            store.window(&channel.id).map(|w| {
                (
                    w.is_loaded(),
                    w.last_seq() == 0
                        && w.messages().is_empty()
                        && store.outgoing(&channel.id).next().is_none(),
                    w.error().map(|(page, why)| (page, why.to_owned())),
                )
            })
        });
        let id = channel.id.clone();
        let pane = self.channel_pane(channel, cx);
        let (list, retry) = (pane.list.clone(), pane.retry.clone());
        let try_again = |id: String, cx: &mut Context<Self>| {
            button(
                "server-messages-retry",
                "Try again",
                ButtonStyle::Secondary,
                &retry,
                theme,
            )
            .on_click(cx.listener(move |view, _, _, cx| view.retry_history(&id, cx)))
        };
        match window {
            Some((false, _, Some((Page::Latest, why)))) => Shown::Failed(
                kizuna_ui_kit::status::empty_state(
                    "server-messages-failed",
                    Icon::Hash,
                    "Messages couldn't load",
                    why,
                    theme,
                )
                .debug_selector(|| "server-messages-failed".into())
                .child(try_again(id, cx))
                .into_any_element(),
                retry.clone(),
            ),
            None | Some((false, _, _)) => Shown::Loading(placeholders()),
            Some((true, true, _)) => Shown::Empty,
            Some((true, false, error)) => {
                let entry = list.focus_handle(cx);
                // Older or newer pages that failed: why, with Try again,
                // above the list.
                let failed = error
                    .filter(|(page, _)| *page != Page::Latest)
                    .map(|(_, why)| {
                        div()
                            .debug_selector(|| "server-page-failed".into())
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(space::S3))
                            .px(px(space::S4))
                            .py(px(space::S2))
                            .child(text::secondary(why, theme).flex_1())
                            .child(try_again(id, cx).compact())
                    });
                let (enter, menu_key) = (channel.id.clone(), channel.id.clone());
                Shown::List(
                    div()
                        .key_context(LIST)
                        .size_full()
                        .max_w(px(layout::READING_MAX))
                        .flex()
                        .flex_col()
                        // A message's actions: a failed one of yours' Retry
                        // sending and Delete draft.
                        .on_action(cx.listener(move |view, _: &MessageActions, window, cx| {
                            if !view.open_message_actions(&enter, window, cx) {
                                cx.propagate();
                            }
                        }))
                        .on_action(cx.listener(move |view, _: &OpenContextMenu, window, cx| {
                            if !view.open_message_actions(&menu_key, window, cx) {
                                cx.propagate();
                            }
                        }))
                        .children(failed)
                        .child(div().flex_1().min_h_0().child(list))
                        .into_any_element(),
                    entry,
                )
            }
        }
    }

    /// The composer for `channel` (the person may post there) and its
    /// focus (F6's Composer region).
    pub(super) fn server_composer(
        &mut self,
        workspace: &str,
        channel: &Channel,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, FocusHandle) {
        let c = theme.colors;
        let pane = self.channel_pane(channel, cx);
        let (composer, send_button) = (pane.composer.clone(), pane.send_button.clone());
        let focus = composer.read(cx).focus_handle().clone();
        let writing = focus.contains_focused(window, cx);
        let (workspace, id) = (workspace.to_owned(), channel.id.clone());
        let send = icon_button(
            "server-send",
            Icon::SendHorizontal,
            "Send",
            &send_button,
            theme,
        )
        .compact()
        .fg(c.accent_text)
        .on_click(cx.listener(move |view, _, _, cx| {
            view.send_server_message(&workspace, &id, cx);
        }));
        let element = div()
            .flex_none()
            .w_full()
            .max_w(px(layout::READING_MAX))
            .px(px(space::S4))
            .pt(px(space::S1))
            .pb(px(space::S4))
            .child(
                field_frame("server-composer", writing, theme)
                    .debug_selector(|| "server-composer".into())
                    .child(div().pt(px(space::S1)).child(composer))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .pl(px(space::S4))
                            .pr(px(space::S2))
                            .pb(px(space::S1_5))
                            .child(div().flex_1())
                            .child(send),
                    ),
            )
            .into_any_element();
        (element, focus)
    }

    /// Screen readers hear arrivals here (polite; a new count each time,
    /// so the same words can be heard again).
    pub(super) fn server_arrivals_region(&self) -> Option<AnyElement> {
        let (words, count) = self.server_messages.heard.clone()?;
        Some(a11y::live_region(("server-arrivals", count), words, false).into_any_element())
    }
}

/// Message-shaped placeholders while the first page loads (read as
/// "Loading messages", busy).
fn placeholders() -> AnyElement {
    let message = |i: usize, width: f32| {
        div()
            .flex()
            .gap(px(AVATAR_GAP))
            .child(skeleton().size(px(AVATAR)).rounded_full())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .pt(px(space::S1))
                    .child(skeleton().w(px(96.0 + 24.0 * i as f32)))
                    .child(skeleton().w(px(width))),
            )
    };
    loading("server-messages-loading", "Loading messages")
        .debug_selector(|| "server-messages-loading".into())
        .size_full()
        .max_w(px(layout::READING_MAX))
        .flex()
        .flex_col()
        .justify_end()
        .gap(px(space::S4))
        .px(px(space::S4))
        .pb(px(space::S4))
        .child(message(0, 280.0))
        .child(message(1, 220.0))
        .child(message(2, 300.0))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_refusals_read_plainly() {
        let text = MessageKind::Text("Hello".into());
        assert_eq!(
            row_label("Mei Chen", "10:42", &text, "general"),
            "Mei Chen, 10:42: Hello"
        );
        assert_eq!(
            row_label("Ada", "10:40", &MessageKind::Joined, "general"),
            "Ada joined #general., 10:40"
        );
        assert_eq!(
            refusal(&BackendError::RateLimited {
                retry_after: std::time::Duration::from_millis(1500)
            }),
            "Slow down. You can send again in 2 seconds."
        );
        assert_eq!(
            refusal(&BackendError::Server(
                "You can't post in this channel.".into()
            )),
            "You can't post in this channel."
        );
        assert_eq!(spoken("two\nlines  here"), "two lines here");
        let long = spoken(&"a".repeat(SPOKEN_MAX + 10));
        assert_eq!(long.chars().count(), SPOKEN_MAX + 1);
        assert!(long.ends_with('…'));
        // A time is hours and minutes.
        let t = clock(1_700_000_000_000);
        assert_eq!(t.len(), 5);
        assert_eq!(t.as_bytes()[2], b':');
        assert_eq!(
            row_label("Mei Chen", "10:42", &MessageKind::Unreadable, "general"),
            "Mei Chen, 10:42: This message can't be shown."
        );
        assert_eq!(new_messages(1, "general"), "1 new message in #general");
        assert_eq!(new_messages(3, "general"), "3 new messages in #general");
        // Yours on their way (slice 6.3).
        assert_eq!(delivery_label(&Delivery::Sending), ", sending");
        assert_eq!(delivery_label(&Delivery::Queued), ", queued");
        assert_eq!(
            delivery_label(&Delivery::Failed(BackendError::Server("Not now.".into()))),
            ", couldn't send: Not now."
        );
        assert_eq!(
            delivery_label(&Delivery::Failed(BackendError::RateLimited {
                retry_after: std::time::Duration::from_secs(2)
            })),
            ", couldn't send: Too many messages at once."
        );
    }

    /// Slice 6.3: taken by the server, a message eases from pending to
    /// solid over the base duration.
    #[test]
    fn sent_messages_fade_solid() {
        let t = Instant::now();
        assert_eq!(solidity(None, t), (1.0, false));
        assert_eq!(solidity(Some(t), t), (PENDING_OPACITY, true));
        let (half, easing) = solidity(Some(t), t + ACK_FADE / 2);
        assert!(half > PENDING_OPACITY && half < 1.0 && easing);
        assert_eq!(solidity(Some(t), t + ACK_FADE), (1.0, false));
    }

    #[test]
    fn days_are_named_from_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let ago = |days: i64| day_label(today - chrono::Days::new(days.unsigned_abs()), today);
        assert_eq!(ago(0), "Today");
        assert_eq!(ago(1), "Yesterday");
        assert_eq!(ago(2), "Thursday");
        assert_eq!(ago(6), "Sunday");
        assert_eq!(ago(7), "Saturday, November 28");
        assert_eq!(ago(300), "Sunday, February 8");
        assert_eq!(ago(400), "Friday, October 31, 2025");
        let tomorrow = today + chrono::Days::new(1);
        assert_eq!(day_label(tomorrow, today), "Today", "a clock running fast");
    }

    fn said(id: &str, seq: u64, at_ms: i64) -> ChatMessage {
        ChatMessage {
            channel_id: "general".into(),
            id: id.into(),
            seq,
            author_id: "mei".into(),
            kind: MessageKind::Text("hi".into()),
            created_at_ms: at_ms,
        }
    }

    #[test]
    fn rows_divide_days_and_change_in_runs() {
        use chrono::TimeZone as _;
        let noon = |day: u32| {
            chrono::Local
                .with_ymd_and_hms(2026, 12, day, 12, 0, 0)
                .unwrap()
                .timestamp_millis()
        };
        let day = |d: u32| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let m = |id: &str| Entry::Message(id.into());
        let messages = [
            said("a", 1, noon(3)),
            said("b", 2, noon(3) + 60_000),
            said("c", 3, noon(4)),
        ];
        let rows = entries(&messages, &[], false);
        assert_eq!(
            rows,
            [
                Entry::Top {
                    start: true,
                    first: Some("a".into())
                },
                Entry::Day {
                    date: day(3),
                    first: "a".into()
                },
                m("a"),
                m("b"),
                Entry::Day {
                    date: day(4),
                    first: "c".into()
                },
                m("c"),
            ]
        );
        // One arrives: added at the end.
        let more = [messages.to_vec(), vec![said("d", 4, noon(4) + 1)]].concat();
        assert_eq!(
            diff(&rows, &entries(&more, &[], false)),
            Some(vec![(6, 0, 1)])
        );
        // An older page above: the top row and the day it joins are
        // replaced (new rows, then the old ones go).
        let older = [vec![said("z", 0, noon(3) - 1)], messages.to_vec()].concat();
        assert_eq!(
            diff(&rows, &entries(&older, &[], true)),
            Some(vec![(0, 2, 3)])
        );
        // The oldest dropped (far below, the newest loaded).
        assert_eq!(
            diff(&rows, &entries(&messages[2..], &[], true)),
            Some(vec![(0, 4, 1)])
        );
        // Nothing in common: start again.
        assert_eq!(
            diff(&rows, &entries(&[said("q", 9, noon(5))], &[], false)),
            None
        );
        assert_eq!(diff(&[], &rows), Some(vec![(0, 0, 6)]));

        // Slice 6.3: yours on their way after the messages, in the order
        // written; the day's divider only when it's a later day.
        let pending = [
            ("local-1".to_owned(), noon(4)),
            ("local-2".to_owned(), noon(5)),
        ];
        let with = entries(&messages, &pending, false);
        assert_eq!(
            with[6..],
            [
                Entry::Pending("local-1".into()),
                Entry::Day {
                    date: day(5),
                    first: "local-2".into()
                },
                Entry::Pending("local-2".into()),
            ]
        );
        let behind = [("local-1".to_owned(), noon(3))];
        assert_eq!(
            entries(&messages, &behind, false)[6..],
            [Entry::Pending("local-1".into())],
            "a clock behind the server's: no day back"
        );
        // Answered: the message takes the row's place (new row, old gone).
        let one = [("local-1".to_owned(), noon(4) + 2)];
        let mine = [messages.to_vec(), vec![said("d", 4, noon(4) + 1)]].concat();
        assert_eq!(
            diff(
                &entries(&messages, &one, false),
                &entries(&mine, &[], false)
            ),
            Some(vec![(6, 1, 1)])
        );
    }
}

#[cfg(test)]
mod shell_tests {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;
    use std::time::Instant;

    use gpui::{TestAppContext, VisualTestContext};
    use kizuna_session::{
        Backend, BackendError, ChatMessage, Command, CommandId, Event, Invite, MessageKind,
        MockBackend, NOT_SENT, Network, Push, Reply, Session, Simulation, Status, Workspace,
        WorkspaceKind, WorkspaceVisibility,
    };

    use super::super::views::tests::{focused, key, press};
    use super::super::workspaces::tests::{make_kind, on_a_server_with, settle};
    use super::super::{COMPOSER, MESSAGES, SIDEBAR};
    use super::*;

    /// The mock as the server, plus what a test pushes and sends it makes
    /// fail.
    struct Wired {
        inner: MockBackend,
        pushes: Rc<RefCell<Vec<Event>>>,
        fail_sends: Rc<RefCell<bool>>,
        fail_history: Rc<RefCell<bool>>,
        lose_sends: Rc<RefCell<bool>>,
        failing: HashSet<CommandId>,
        /// Sends the server takes whose answers (and pushes) are lost.
        losing: HashSet<CommandId>,
        /// Their messages, whose pushes are lost too.
        lost: Vec<String>,
    }

    impl Wired {
        /// Sends `command` as `id` (`again`: sent again under it).
        fn go(&mut self, id: Option<CommandId>, command: Command, now: Instant) -> CommandId {
            let send = matches!(command, Command::SendMessage { .. });
            let fails = match command {
                Command::SendMessage { .. } => *self.fail_sends.borrow(),
                Command::FetchHistory { .. } => *self.fail_history.borrow(),
                _ => false,
            };
            // Failing, it never reaches the server: a ping's round trip,
            // then the refusal.
            let command = if fails { Command::Ping } else { command };
            let id = match id {
                Some(id) => {
                    self.inner.resend(id, command, now);
                    id
                }
                None => self.inner.send(command, now),
            };
            if fails {
                self.failing.insert(id);
            } else if send && *self.lose_sends.borrow() {
                self.losing.insert(id);
            }
            id
        }
    }

    impl Backend for Wired {
        fn send(&mut self, command: Command, now: Instant) -> CommandId {
            self.go(None, command, now)
        }

        fn resend(&mut self, id: CommandId, command: Command, now: Instant) {
            self.go(Some(id), command, now);
        }

        fn poll(&mut self, now: Instant) -> Vec<Event> {
            let mut events = Vec::new();
            for e in self.inner.poll(now) {
                match e {
                    Event::Reply(id, _) if self.failing.remove(&id) => events.push(Event::Reply(
                        id,
                        Err(BackendError::Server(
                            "The server couldn't take it just now.".into(),
                        )),
                    )),
                    Event::Reply(id, Ok(Reply::MessageSent { id: message, .. }))
                        if self.losing.remove(&id) =>
                    {
                        self.lost.push(message);
                        events.push(Event::Reply(
                            id,
                            Err(BackendError::Server(
                                "The connection dropped before the answer came.".into(),
                            )),
                        ));
                    }
                    Event::Pushed(Push::MessagePosted(m)) if self.lost.contains(&m.id) => {}
                    e => events.push(e),
                }
            }
            events.append(&mut self.pushes.borrow_mut());
            events
        }

        fn next_wake(&self) -> Option<Instant> {
            self.inner.next_wake()
        }

        fn status(&self) -> Status {
            self.inner.status()
        }

        fn simulate(&mut self, simulation: Simulation, now: Instant) -> bool {
            self.inner.simulate(simulation, now)
        }
    }

    /// What a test pushes; sends fail; history pages fail; sends are
    /// taken but their answers lost.
    #[derive(Clone, Default)]
    struct Levers {
        pushes: Rc<RefCell<Vec<Event>>>,
        fail_sends: Rc<RefCell<bool>>,
        fail_history: Rc<RefCell<bool>>,
        lose_sends: Rc<RefCell<bool>>,
    }

    fn wired(
        cx: &mut TestAppContext,
        set_up: impl FnOnce(&mut MockBackend),
    ) -> (
        Entity<ShellView>,
        Entity<Session>,
        Levers,
        &mut VisualTestContext,
    ) {
        let levers = Levers::default();
        let wires = levers.clone();
        let (view, session, cx) = on_a_server_with(
            move |mut inner| {
                set_up(&mut inner);
                Box::new(Wired {
                    inner,
                    pushes: wires.pushes,
                    fail_sends: wires.fail_sends,
                    fail_history: wires.fail_history,
                    lose_sends: wires.lose_sends,
                    failing: HashSet::new(),
                    losing: HashSet::new(),
                    lost: Vec::new(),
                })
            },
            cx,
        );
        (view, session, levers, cx)
    }

    fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    /// The open channel's id and the composer's text and error.
    fn open_id(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, cx| v.open_server_channel_id(cx).expect("open"))
    }

    fn composer(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> (String, Option<String>) {
        let id = open_id(view, cx);
        view.read_with(cx, |v, cx| {
            let t = v.server_messages.panes[&id].composer.read(cx);
            (t.editor().plain_text(), t.error().map(ToString::to_string))
        })
    }

    fn rows(session: &Entity<Session>, channel: &str, cx: &mut VisualTestContext) -> Vec<String> {
        session.read_with(cx, |s, _| {
            s.messages()
                .get(channel)
                .iter()
                .map(|m| {
                    let name = s.people().name(&m.author_id);
                    row_label(&name, &clock(m.created_at_ms), &m.kind, "general")
                })
                .collect()
        })
    }

    /// Into the open channel's composer the way a person gets there: the
    /// channel row, Enter.
    fn into_composer(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(SIDEBAR, window, cx);
        });
        cx.run_until_parked();
        press(view, cx, "enter")
    }

    #[gpui::test]
    fn typing_and_enter_sends_and_the_message_shows_with_your_name(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        assert!(shows(cx, "server-channel-empty"), "nothing yet");
        assert!(shows(cx, "server-composer"));
        // Opening the channel subscribed to it.
        let general = open_id(&view, cx);
        assert_eq!(
            session.read_with(cx, |s, _| s.messages().subscribed().to_vec()),
            std::slice::from_ref(&general)
        );

        // Enter on the open channel puts you in its composer.
        assert_eq!(into_composer(&view, cx), "field:Message #general");
        cx.simulate_input("Hello");
        key(&view, cx, "shift-enter");
        cx.simulate_input("there");
        assert_eq!(
            composer(&view, cx).0,
            "Hello\nthere",
            "Shift-Enter: a new line"
        );
        key(&view, cx, "enter");
        // Slice 6.3: shown at once, sending; the composer is cleared for
        // the next one, which can go before the first is answered.
        assert_eq!(composer(&view, cx), (String::new(), None), "cleared");
        assert!(!shows(cx, "server-channel-empty"));
        assert!(shows(cx, "server-pending-local-1") && shows(cx, "server-sending-local-1"));
        assert!(pending_label(&view, &general, "local-1", cx).ends_with(": Hello\nthere, sending"));
        cx.simulate_input("again");
        key(&view, cx, "enter");
        assert!(shows(cx, "server-pending-local-2"));
        assert!(rows(&session, &general, cx).is_empty(), "not answered yet");
        settle(cx);
        assert_eq!(
            rows(&session, &general, cx).len(),
            2,
            "once each, though pushed too"
        );
        let label = &rows(&session, &general, cx)[0];
        assert!(
            label.starts_with("Ada, ") && label.ends_with(": Hello\nthere"),
            "{label}"
        );
        assert!(rows(&session, &general, cx)[1].ends_with(": again"));
        assert!(shows(cx, "server-message-1") && shows(cx, "server-author-1"));
        assert!(shows(cx, "server-message-2"));
        assert!(!shows(cx, "server-pending-local-1") && !shows(cx, "server-pending-local-2"));
        assert_eq!(
            focused(&view, cx),
            "field:Message #general",
            "still writing"
        );
        // Your own message isn't read back to you.
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned)),
            None
        );

        // Blank: nothing is sent.
        cx.simulate_input("   ");
        key(&view, cx, "enter");
        settle(cx);
        assert_eq!(rows(&session, &general, cx).len(), 2);

        // F6 regions: the composer, then on to the workspaces, the sidebar,
        // the messages (the list).
        let region = |view: &Entity<ShellView>, cx: &mut VisualTestContext| {
            cx.update(|window, cx| view.read(cx).current_region(window, cx))
        };
        assert_eq!(region(&view, cx), Some(COMPOSER));
        for want in ["Workspaces", SIDEBAR, MESSAGES] {
            key(&view, cx, "f6");
            assert_eq!(region(&view, cx), Some(want));
        }
        assert_eq!(focused(&view, cx), "list:Messages in #general");
    }

    #[gpui::test]
    fn someone_else_s_message_appears_with_their_name_and_is_heard(cx: &mut TestAppContext) {
        let (view, session, Levers { pushes, .. }, cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        let message = |id: &str, seq: u64, text: &str| {
            Event::Pushed(Push::MessagePosted(ChatMessage {
                channel_id: general.clone(),
                id: id.into(),
                seq,
                author_id: "mei".into(),
                kind: MessageKind::Text(text.into()),
                created_at_ms: 1_700_000_000_000,
            }))
        };
        pushes.borrow_mut().push(message("m1", 1, "Morning!"));
        session.update(cx, |s, cx| s.retry_now(cx));
        cx.run_until_parked();
        // Shown at once; heard once her name is known.
        assert!(shows(cx, "server-message-1"));
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned)),
            None
        );
        settle(cx);
        assert_eq!(
            rows(&session, &general, cx),
            [format!("Mei Chen, {}: Morning!", clock(1_700_000_000_000))]
        );
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned))
                .as_deref(),
            Some("Mei Chen: Morning!")
        );

        // A burst is heard as a count, not one by one.
        pushes.borrow_mut().extend([
            message("m2", 2, "a"),
            message("m3", 3, "b"),
            message("m4", 4, "c"),
        ]);
        session.update(cx, |s, cx| s.retry_now(cx));
        settle(cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned))
                .as_deref(),
            Some("3 new messages in #general")
        );
        assert_eq!(rows(&session, &general, cx).len(), 4);
        let shown = view.read_with(cx, |v, cx| {
            v.server_messages.panes[&general].list.read(cx).total()
        });
        assert_eq!(shown, 6, "a row each, after the start and the day");
    }

    /// What screen readers hear for your message `local` in `channel`.
    fn pending_label(
        view: &Entity<ShellView>,
        channel: &str,
        local: &str,
        cx: &mut VisualTestContext,
    ) -> String {
        let at = view.read_with(cx, |v, cx| {
            let pane = &v.server_messages.panes[channel];
            let rows = pane.rows.borrow();
            let ix = rows
                .entries
                .iter()
                .position(|e| *e == Entry::Pending(local.to_owned()))
                .expect("a row");
            (pane.list.read(cx).first_loaded(), ix)
        });
        let (list, rows) = view.read_with(cx, |v, _| {
            let pane = &v.server_messages.panes[channel];
            (pane.list.clone(), pane.rows.clone())
        });
        list.update(cx, |l, cx| l.select(at.0 + at.1, cx));
        cx.run_until_parked();
        let (channel, weak) = (channel.to_owned(), view.downgrade());
        cx.update(|window, cx| {
            let position = list.read(cx).active().expect("selected");
            draw_row(
                &rows.borrow(),
                &channel,
                "general",
                position,
                &weak,
                window,
                cx,
            )
            .label
            .to_string()
        })
    }

    fn outbox(session: &Entity<Session>, channel: &str, cx: &mut VisualTestContext) -> usize {
        session.read_with(cx, |s, _| s.messages().outgoing(channel).count())
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = cx.debug_bounds(selector).expect("shows").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
    }

    fn announced(session: &Entity<Session>, cx: &mut VisualTestContext) -> Option<(String, bool)> {
        session.read_with(cx, |s, _| {
            s.announcement().map(|a| (a.text.to_string(), a.urgent))
        })
    }

    /// Slice 6.3: refused, your message stays, failed, with why, Retry and
    /// Delete; screen readers hear it once, politely. Enter on it in the
    /// list opens its actions: Retry sending goes again with the same key.
    #[gpui::test]
    fn a_failed_send_shows_why_and_is_retried_from_its_actions(cx: &mut TestAppContext) {
        let (
            view,
            session,
            Levers {
                fail_sends: fail, ..
            },
            cx,
        ) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        *fail.borrow_mut() = true;
        into_composer(&view, cx);
        cx.simulate_input("Are you there?");
        key(&view, cx, "enter");
        assert_eq!(composer(&view, cx), (String::new(), None), "on its way");
        settle(cx);
        assert!(shows(cx, "server-failed-local-1"));
        assert!(shows(cx, "server-retry-local-1") && shows(cx, "server-delete-local-1"));
        assert!(!shows(cx, "server-sending-local-1"));
        assert!(rows(&session, &general, cx).is_empty());
        assert_eq!(
            announced(&session, cx),
            Some((NOT_SENT.to_owned(), false)),
            "heard once, politely"
        );
        assert!(
            pending_label(&view, &general, "local-1", cx).ends_with(
                ": Are you there?, couldn't send: The server couldn't take it just now."
            )
        );

        // From the keyboard: the list, its newest row, Enter: its actions,
        // on Retry sending.
        *fail.borrow_mut() = false;
        view.update_in(cx, |v, window, cx| v.regions.focus(MESSAGES, window, cx));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "list:Messages in #general");
        key(&view, cx, "end");
        press(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| v.server_messages.menu.is_open()));
        press(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| !v.server_messages.menu.is_open()));
        assert!(shows(cx, "server-sending-local-1"));
        settle(cx);
        assert_eq!(rows(&session, &general, cx).len(), 1);
        assert_eq!(outbox(&session, &general, cx), 0);
        assert!(shows(cx, "server-message-1"));

        // Enter on a message that went through: no actions (yet).
        key(&view, cx, "end");
        press(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| !v.server_messages.menu.is_open()));
    }

    /// Slice 6.3: a send the server took whose answer was lost shows
    /// failed; Retry (the inline link) goes with the same idempotency key,
    /// so the server answers with that message: once, never twice.
    #[gpui::test]
    fn retrying_a_send_that_went_through_shows_it_once(cx: &mut TestAppContext) {
        let (view, session, levers, cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        *levers.lose_sends.borrow_mut() = true;
        into_composer(&view, cx);
        cx.simulate_input("Did it go?");
        key(&view, cx, "enter");
        settle(cx);
        assert!(shows(cx, "server-failed-local-1"));
        assert!(rows(&session, &general, cx).is_empty(), "nothing came back");
        *levers.lose_sends.borrow_mut() = false;
        click(cx, "server-retry-local-1");
        settle(cx);
        assert_eq!(
            rows(&session, &general, cx).len(),
            1,
            "the first result, not a second message"
        );
        assert!(shows(cx, "server-message-1"));
        assert_eq!(outbox(&session, &general, cx), 0);
        // The next one is the channel's second.
        into_composer(&view, cx);
        cx.simulate_input("Yes");
        key(&view, cx, "enter");
        settle(cx);
        assert!(shows(cx, "server-message-2"));
    }

    /// Slice 6.3: a failed message can be deleted, never sent: from the
    /// inline link, or Delete draft in its actions.
    #[gpui::test]
    fn a_failed_message_can_be_deleted(cx: &mut TestAppContext) {
        let (
            view,
            session,
            Levers {
                fail_sends: fail, ..
            },
            cx,
        ) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        *fail.borrow_mut() = true;
        into_composer(&view, cx);
        for text in ["First", "Second"] {
            cx.simulate_input(text);
            key(&view, cx, "enter");
        }
        settle(cx);
        assert_eq!(outbox(&session, &general, cx), 2);
        click(cx, "server-delete-local-1");
        assert!(!shows(cx, "server-pending-local-1"));
        assert_eq!(outbox(&session, &general, cx), 1);
        // The other from its actions: Retry sending, then Delete draft.
        view.update_in(cx, |v, window, cx| v.regions.focus(MESSAGES, window, cx));
        cx.run_until_parked();
        key(&view, cx, "end");
        press(&view, cx, "enter");
        key(&view, cx, "down");
        press(&view, cx, "enter");
        assert_eq!(outbox(&session, &general, cx), 0);
        assert!(!shows(cx, "server-pending-local-2"));
        settle(cx);
        assert!(rows(&session, &general, cx).is_empty(), "never sent");
        assert!(shows(cx, "server-channel-empty"));
    }

    /// Slice 6.3: written offline, your message shows queued, and goes once
    /// the connection is back; taken by the server, it fades solid.
    #[gpui::test]
    fn offline_it_queues_and_sent_it_fades_solid(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        cx.update(|_, cx| cx.set_reduce_motion(false));
        session.update(cx, |s, cx| {
            s.simulate(Simulation::Network(Network::Offline), cx);
        });
        cx.run_until_parked();
        into_composer(&view, cx);
        cx.simulate_input("Later");
        key(&view, cx, "enter");
        assert!(shows(cx, "server-queued-local-1"));
        assert!(pending_label(&view, &general, "local-1", cx).ends_with(": Later, queued"));
        session.update(cx, |s, cx| {
            s.simulate(Simulation::Network(Network::Normal), cx);
        });
        // Connected again, then answered: the message, fading in.
        let mut fading = None;
        for _ in 0..200 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            cx.run_until_parked();
            fading = view.read_with(cx, |v, _| {
                v.server_messages.panes[&general]
                    .rows
                    .borrow()
                    .acked
                    .values()
                    .next()
                    .copied()
            });
            if fading.is_some() {
                break;
            }
        }
        let since = fading.expect("taken by the server");
        assert!(shows(cx, "server-message-1"));
        assert!(!shows(cx, "server-pending-local-1"));
        assert!(solidity(Some(since), since).0 < 1.0);
        assert_eq!(solidity(Some(since), since + ACK_FADE), (1.0, false));
    }

    #[gpui::test]
    fn a_read_only_channel_has_no_composer(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |mock| {
            let theirs = Workspace {
                id: "6a0c7a52-9a52-4c43-9c5b-2a58b8d4e7a1".into(),
                slug: "garden".into(),
                name: "Garden".into(),
                kind: WorkspaceKind::Community,
                owner_id: "someone".into(),
                default_channel: None,
                member_count: 4,
                created_at_ms: 1,
                joined_at_ms: 1,
                visibility: WorkspaceVisibility::Private,
            };
            mock.add_invite_to(
                theirs.clone(),
                Invite {
                    code: "8XK2PQ7M4D9R".into(),
                    workspace_id: theirs.id.clone(),
                    created_by: "someone".into(),
                    created_by_name: "Grace".into(),
                    uses: 0,
                    max_uses: None,
                    expires_at_ms: None,
                    created_at_ms: 1,
                    revoked: false,
                },
            );
        });
        session.update(cx, |s, cx| {
            s.accept_invite("8XK2PQ7M4D9R", cx);
        });
        settle(cx);
        assert!(shows(cx, "server-composer"), "#general: they may post");
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(SIDEBAR, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(key(&view, cx, "home down"), "channel:rules");
        // Opening it doesn't go to a composer: there is none.
        assert_eq!(press(&view, cx, "enter"), "channel:rules");
        assert!(!shows(cx, "server-composer"));
        assert!(shows(cx, "server-composer-read-only"));
        // Both are subscribed (it was opened).
        settle(cx);
        assert_eq!(
            session.read_with(cx, |s, _| s.messages().subscribed().len()),
            2
        );
    }

    /// A channel's list (test reads).
    fn list(
        view: &Entity<ShellView>,
        channel: &str,
        cx: &mut VisualTestContext,
    ) -> Entity<VirtualList> {
        view.read_with(cx, |v, _| v.server_messages.panes[channel].list.clone())
    }

    /// The seqs of the messages loaded in `channel`, first and last.
    fn loaded(session: &Entity<Session>, channel: &str, cx: &mut VisualTestContext) -> (u64, u64) {
        session.read_with(cx, |s, _| {
            let all = s.messages().get(channel);
            (all[0].seq, all[all.len() - 1].seq)
        })
    }

    /// Where message `seq` was drawn (its top), if it shows.
    fn drawn_at(cx: &mut VisualTestContext, seq: u64) -> Option<gpui::Pixels> {
        let selector: &'static str = Box::leak(format!("server-message-{seq}").into_boxed_str());
        cx.debug_bounds(selector).map(|b| b.top())
    }

    /// Makes the row `rows_down` below the oldest loaded one the top of
    /// the view (as scrolling up does), and lets the pages load; the seq
    /// of the message there.
    fn scroll_up(
        view: &Entity<ShellView>,
        session: &Entity<Session>,
        channel: &str,
        rows_down: usize,
        cx: &mut VisualTestContext,
    ) -> u64 {
        let (list, rows) = view.read_with(cx, |v, _| {
            let pane = &v.server_messages.panes[channel];
            (pane.list.clone(), pane.rows.clone())
        });
        let mut ix = rows_down;
        let id = loop {
            if let Entry::Message(id) = &rows.borrow().entries[ix] {
                break id.clone();
            }
            ix += 1;
        };
        list.update(cx, |l, cx| {
            let first = l.first_loaded();
            l.select(first + ix, cx);
        });
        cx.run_until_parked();
        session.read_with(cx, |s, _| {
            s.messages()
                .get(channel)
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.seq)
                .expect("loaded")
        })
    }

    fn heard(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> Option<String> {
        view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned))
    }

    /// Slice 6.2: a long channel opens at its newest page, with day
    /// dividers; scrolling up loads older pages above what shows, which
    /// stays where it is; far up, the newest end is let go.
    #[gpui::test]
    fn scrolling_up_loads_older_pages_and_what_shows_stays_put(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |mock| mock.set_history(1_000));
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        assert_eq!(loaded(&session, &general, cx), (881, 1_000));
        assert!(shows(cx, "server-message-1000"), "the newest shows");
        assert!(!shows(cx, "server-channel-empty") && !shows(cx, "server-channel-start"));
        // The newest messages are today's (the mock's end a minute ago).
        let days: Vec<NaiveDate> = view.read_with(cx, |v, _| {
            v.server_messages.panes[&general]
                .rows
                .borrow()
                .entries
                .iter()
                .filter_map(|e| match e {
                    Entry::Day { date, .. } => Some(*date),
                    _ => None,
                })
                .collect()
        });
        let today = chrono::Local::now().date_naive();
        assert!(!days.is_empty());
        assert!(days.windows(2).all(|d| d[0] < d[1]), "a divider per day");
        assert!(today - *days.last().unwrap() <= chrono::TimeDelta::days(1));

        // Up near the oldest loaded: the page above loads, and the row at
        // the top doesn't move.
        let seq = scroll_up(&view, &session, &general, 5, cx);
        let before = drawn_at(cx, seq).expect("in view");
        settle(cx);
        assert_eq!(loaded(&session, &general, cx), (761, 1_000));
        assert_eq!(drawn_at(cx, seq), Some(before), "stays put");
        let l = list(&view, &general, cx);
        assert_eq!(
            l.read_with(cx, |l, _| l.first_loaded()),
            760,
            "older rows above"
        );

        // Two pages more: the newest end is let go; Jump to present shows.
        for _ in 0..2 {
            let seq = scroll_up(&view, &session, &general, 5, cx);
            let before = drawn_at(cx, seq);
            settle(cx);
            assert_eq!(drawn_at(cx, seq), before, "stays put");
        }
        assert_eq!(loaded(&session, &general, cx), (521, 880));
        assert!(l.read_with(cx, |l, _| l.unloaded_after() > 0));
        assert!(shows(cx, "jump-to-latest"));
    }

    /// Slice 6.2: away from the newest, new messages are counted and heard
    /// politely; Jump to present (a tab stop) comes back to them.
    #[gpui::test]
    fn jump_to_present_comes_back_and_counts_what_arrived(cx: &mut TestAppContext) {
        let (view, session, Levers { pushes, .. }, cx) = wired(cx, |mock| mock.set_history(1_000));
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        for _ in 0..3 {
            scroll_up(&view, &session, &general, 5, cx);
            settle(cx);
        }
        assert!(session.read_with(cx, |s, _| {
            !s.messages().window(&general).unwrap().at_latest()
        }));

        // Someone writes meanwhile: counted, not loaded; heard.
        pushes
            .borrow_mut()
            .push(Event::Pushed(Push::MessagePosted(ChatMessage {
                channel_id: general.clone(),
                id: "late".into(),
                seq: 1_001,
                author_id: "mei".into(),
                kind: MessageKind::Text("Anyone?".into()),
                created_at_ms: 1_700_000_000_000,
            })));
        session.update(cx, |s, cx| s.retry_now(cx));
        cx.run_until_parked();
        assert_eq!(
            heard(&view, cx).as_deref(),
            Some("1 new message in #general")
        );
        let l = list(&view, &general, cx);
        assert_eq!(l.read_with(cx, |l, _| l.unseen()), 1);
        assert_eq!(loaded(&session, &general, cx), (521, 880));

        // The pill, from the keyboard: the newest page again, at the bottom.
        view.update_in(cx, |v, window, cx| v.regions.focus(MESSAGES, window, cx));
        cx.run_until_parked();
        super::super::views::tests::tab_to(&view, cx, "button:1 new message");
        press(&view, cx, "enter");
        settle(cx);
        assert_eq!(loaded(&session, &general, cx).1, 1_000);
        assert!(session.read_with(cx, |s, _| {
            s.messages().window(&general).unwrap().at_latest()
        }));
        assert!(shows(cx, "server-message-1000"));
        assert!(!shows(cx, "jump-to-latest"));
        assert_eq!(l.read_with(cx, |l, _| l.unloaded_after()), 0);
    }

    /// Slice 6.2: a short channel shows its start; a message whose key is
    /// gone reads muted.
    #[gpui::test]
    fn a_short_channel_shows_its_start_and_unreadable_messages_muted(cx: &mut TestAppContext) {
        let (view, session, Levers { pushes, .. }, cx) = wired(cx, |mock| mock.set_history(3));
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        assert!(
            shows(cx, "server-channel-start"),
            "This is the start of #general."
        );
        assert!(!shows(cx, "server-older"));
        pushes
            .borrow_mut()
            .push(Event::Pushed(Push::MessagePosted(ChatMessage {
                channel_id: general.clone(),
                id: "gone".into(),
                seq: 4,
                author_id: "mei".into(),
                kind: MessageKind::Unreadable,
                created_at_ms: 1_700_000_000_000,
            })));
        session.update(cx, |s, cx| s.retry_now(cx));
        settle(cx);
        assert!(shows(cx, "server-unreadable-4"));
        assert_eq!(
            rows(&session, &general, cx).last().map(String::as_str),
            Some(
                format!(
                    "Mei Chen, {}: This message can't be shown.",
                    clock(1_700_000_000_000)
                )
                .as_str()
            )
        );
        assert_eq!(
            heard(&view, cx).as_deref(),
            Some("Mei Chen: This message can't be shown.")
        );
    }

    /// Slice 6.2: placeholders while the first page loads; failing, why,
    /// and Try again.
    #[gpui::test]
    fn the_first_page_failing_says_why_and_tries_again(cx: &mut TestAppContext) {
        let (
            view,
            session,
            Levers {
                fail_history: fail, ..
            },
            cx,
        ) = wired(cx, |mock| mock.set_history(10));
        *fail.borrow_mut() = true;
        session.update(cx, |s, cx| {
            s.create_workspace("Book club", WorkspaceKind::Team, cx);
        });
        // Made and opened: its first page is on its way.
        for _ in 0..40 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(1));
            cx.run_until_parked();
            if shows(cx, "server-messages-loading") {
                break;
            }
        }
        assert!(shows(cx, "server-messages-loading"));
        settle(cx);
        assert!(shows(cx, "server-messages-failed"));
        assert!(!shows(cx, "server-channel-empty"), "not empty: unknown");
        let general = open_id(&view, cx);
        *fail.borrow_mut() = false;
        view.update_in(cx, |v, window, cx| v.regions.focus(MESSAGES, window, cx));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "button:Try again");
        press(&view, cx, "enter");
        settle(cx);
        assert_eq!(loaded(&session, &general, cx), (1, 10));
        assert!(shows(cx, "server-message-10") && shows(cx, "server-channel-start"));
    }
}
