//! The Virtual list page (slice 1.8): 100 000 made-up messages in a
//! [`VirtualList`], drawn as §9 messages. The same rows feed the frame-time
//! bench (`benches/virtual_list.rs`).
//!
//! Every message is computed from its position, so nothing is stored and the
//! same position always reads the same: who wrote it, when, and what.

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled,
    Subscription, div, px,
};

use super::{Gallery, PEOPLE, para};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::theme::{ActiveTheme, Theme};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::typography::{self, TypographyExt};
use kizuna_ui_kit::virtual_list::{Row, VirtualList, VirtualListEvent};

/// Messages in the made-up channel.
pub const MESSAGES: usize = 100_000;
/// Loaded at first, and per page of older history.
pub const PAGE: usize = 200;
/// Avatar size and the gap after it (§9 Message).
const AVATAR: f32 = 36.0;
const AVATAR_GAP: f32 = space::S3;

const WORDS: [&str; 48] = [
    "the", "build", "is", "green", "again", "can", "someone", "review", "my", "change", "to",
    "deploy", "notes", "before", "lunch", "I", "think", "we", "should", "ship", "it", "today",
    "tomorrow", "looks", "good", "thanks", "for", "fixing", "flaky", "test", "on", "the",
    "staging", "server", "meeting", "moved", "to", "three", "design", "review", "doc", "is",
    "ready", "please", "take", "a", "look", "here",
];

/// One made-up message.
pub struct Message {
    pub author_id: &'static str,
    pub author: &'static str,
    /// "HH:MM".
    pub time: String,
    pub text: String,
    /// The first of a run by one author (shows the avatar and name).
    pub starts_group: bool,
}

/// SplitMix64: a fixed, fast hash of a position.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Who wrote the message at `position` (runs of one to a few by one person).
fn author_of(position: usize) -> usize {
    let run = (position as u64) * 5 / 12;
    (mix(run) % PEOPLE.len() as u64) as usize
}

/// The message at `position` (0 = oldest; positions past [`MESSAGES`] are
/// the newer ones added in the Gallery).
#[must_use]
pub fn message(position: usize) -> Message {
    let author = author_of(position);
    let (author_id, name, _) = PEOPLE[author];
    let minutes = position * 2;
    let seed = mix(position as u64 ^ 0x5eed);
    // Mostly one line; one in ten runs to several.
    let words = if seed.is_multiple_of(10) {
        40 + seed % 80
    } else {
        3 + seed % 24
    };
    let mut text = String::new();
    for i in 0..words {
        let word = WORDS[(mix(seed.wrapping_add(i)) % WORDS.len() as u64) as usize];
        if i > 0 {
            text.push(' ');
        }
        text.push_str(word);
    }
    if let Some(first) = text.get(..1) {
        let upper = first.to_uppercase();
        text.replace_range(..1, &upper);
    }
    text.push('.');
    Message {
        author_id,
        author: name,
        time: format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60),
        text,
        starts_group: position == 0 || author_of(position - 1) != author,
    }
}

/// The message at `position` as a list row (§9 Message: avatar 36 + 12 gap;
/// author in Body strong and the time in Caption on the first line of a
/// run; Body text).
#[must_use]
pub fn row(position: usize, theme: &Theme) -> Row {
    let c = theme.colors;
    let m = message(position);
    let label = format!("{}, {}, {}", m.author, m.time, m.text);
    let body = div()
        .type_style(&typography::BODY)
        .text_color(c.text_primary)
        .child(m.text);
    let element = if m.starts_group {
        div()
            .flex()
            .gap(px(AVATAR_GAP))
            .px(px(space::S4))
            .pt(px(space::S4))
            .pb(px(space::S0_5))
            .child(avatar(("avatar", position), m.author_id, m.author, AVATAR).decorative())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(space::S2))
                            .child(
                                div()
                                    .type_style(&typography::BODY_STRONG)
                                    .text_color(c.text_primary)
                                    .child(m.author),
                            )
                            .child(
                                div()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(m.time),
                            ),
                    )
                    .child(body),
            )
    } else {
        div()
            .flex()
            .px(px(space::S4))
            .py(px(space::S0_5))
            .child(div().flex_none().w(px(AVATAR + AVATAR_GAP)))
            .child(div().flex_1().min_w_0().child(body))
    };
    Row {
        space_before: 0.0,
        label: label.into(),
        element: element.into_any_element(),
    }
}

/// The made-up channel's list: the newest [`PAGE`] loaded, older pages
/// loaded as the reader nears them.
pub fn channel<V: 'static>(cx: &mut Context<V>) -> (Entity<VirtualList>, Subscription) {
    let list = cx.new(|cx| {
        VirtualList::new(
            "Messages in #design",
            MESSAGES,
            PAGE,
            |position, _, cx: &mut App| row(position, cx.theme()),
            cx,
        )
    });
    let older = cx.subscribe(&list, |_, list, event: &VirtualListEvent, cx| match event {
        VirtualListEvent::NeedOlder => list.update(cx, |l, cx| l.prepend(PAGE, cx)),
        // Its whole history is loaded below the oldest row.
        VirtualListEvent::NeedNewer | VirtualListEvent::NeedLatest => {}
    });
    (list, older)
}

/// Groups a count with commas ("100,000").
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

impl Gallery {
    pub(super) fn virtual_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let list = self.history.read(cx);
        let mut state = format!(
            "Loaded {} of {}",
            thousands(list.loaded()),
            thousands(list.total())
        );
        if let Some(active) = list.active() {
            state.push_str(&format!(" · on message {}", thousands(active + 1)));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(para(
                "history-about",
                "100,000 made-up messages. Only the rows on screen are laid out; older \
                 pages load as you near the top, and what you are reading stays put. Tab \
                 into the list, then ↑ ↓, Page Up / Page Down, Home / End.",
                c.text_secondary,
            ))
            .child(
                div()
                    .id("history-frame")
                    .debug_selector(|| "history-frame".into())
                    .w_full()
                    .max_w(px(860.0))
                    .h(px(480.0))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(c.border_subtle)
                    .bg(c.bg_app)
                    .overflow_hidden()
                    .child(self.history.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        button(
                            "history-new",
                            "New message",
                            ButtonStyle::Secondary,
                            &self.history_new,
                            &theme,
                        )
                        .on_click(cx.listener(|g, _, _, cx| {
                            g.history.update(cx, |l, cx| l.arrive(1, cx));
                            cx.notify();
                        })),
                    )
                    .child(para("history-state", state, c.text_muted)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_stable_and_vary() {
        let a = message(3_411);
        let b = message(3_411);
        assert_eq!(
            (a.author, a.time.clone(), a.text.clone()),
            (b.author, b.time, b.text)
        );
        // Runs by one author, and long messages, both occur.
        let groups = (1..1_000).filter(|&p| message(p).starts_group).count();
        assert!((200..900).contains(&groups), "{groups} groups");
        assert!((0..1_000).any(|p| message(p).text.split(' ').count() > 40));
        assert!(a.text.ends_with('.') && a.text.chars().next().is_some_and(char::is_uppercase));
    }
}
