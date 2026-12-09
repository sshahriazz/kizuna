//! 100,000 made-up messages (moved from v1's Gallery `history.rs`), drawn from the theme's
//! tokens. Every message is computed from its position, so nothing is stored and the same
//! position always reads the same: who wrote it, when, and what.

use gpui::{App, ParentElement as _, SharedString, Styled as _, div};
use kizuna_ui_kit::virtual_list::Row;
use kizuna_ui_kit::{ActiveTheme as _, TypographyExt as _};

/// Messages in the made-up channel.
pub const MESSAGES: usize = 100_000;
/// Loaded at first, and per page of older history.
pub const PAGE: usize = 200;

const PEOPLE: [&str; 6] = [
    "Mei Chen",
    "Aiko Tanaka",
    "Mateo Ruiz",
    "Sam Okafor",
    "Ines Duarte",
    "Lena Vogel",
];

const WORDS: [&str; 48] = [
    "the", "build", "is", "green", "again", "can", "someone", "review", "my", "change", "to",
    "deploy", "notes", "before", "lunch", "I", "think", "we", "should", "ship", "it", "today",
    "tomorrow", "looks", "good", "thanks", "for", "fixing", "flaky", "test", "on", "the",
    "staging", "server", "meeting", "moved", "to", "three", "design", "review", "doc", "is",
    "ready", "please", "take", "a", "look", "here",
];

/// One made-up message.
pub struct Message {
    pub author: &'static str,
    /// "HH:MM".
    pub time: String,
    pub text: String,
    /// The first of a run by one author (shows the name, with space above).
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

/// The message at `position` (0 = oldest; positions past [`MESSAGES`] are newer ones added in
/// a test).
pub fn message(position: usize) -> Message {
    let author = author_of(position);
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
        author: PEOPLE[author],
        time: format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60),
        text,
        starts_group: position == 0 || author_of(position - 1) != author,
    }
}

/// The message at `position` as a list row: the name and time on the first of a run, with
/// `space-message-group` above it; the text in `body`.
pub fn row(position: usize, cx: &App) -> Row {
    let theme = cx.theme();
    let m = message(position);
    let label = SharedString::from(format!("{}, {}, {}", m.author, m.time, m.text));
    let body = div()
        .type_style(&theme.text.body)
        .text_color(theme.colors.text_primary)
        .child(m.text);
    let mut element = div()
        .px(theme.space.message_x)
        .pb(theme.space.message_y)
        .pl(theme.space.message_x + theme.size.avatar_message + theme.space.avatar_gap)
        .flex()
        .flex_col();
    if m.starts_group {
        element = element.pt(theme.space.message_y).child(
            div()
                .flex()
                .gap(theme.space.s2)
                .child(div().type_style(&theme.text.body_strong).child(m.author))
                .child(
                    div()
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.text_muted)
                        .child(m.time),
                ),
        );
    }
    let space = if m.starts_group {
        theme.space.message_group
    } else {
        gpui::Pixels::ZERO
    };
    Row::new(label, element.child(body)).space_before(space)
}
