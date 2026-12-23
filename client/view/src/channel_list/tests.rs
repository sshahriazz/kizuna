//! The channel list's rows, grouping, words and states, on an engine with
//! a scripted backend.

use kizuna_client_core::backend::{ApiError, BackendError, ChannelKind, ErrorCode, Event};
use kizuna_client_engine::retry::HOLD_MAX;

use super::*;
use crate::tests::{ask, category, channel, engine, id, list, load, now, open, ws};

/// The server is down, with `words`, and names a wait longer than the
/// engine holds a command to go again ([`HOLD_MAX`]): the engine doesn't
/// send the fetch again by itself, so this is its answer at once.
fn down(words: &str) -> BackendError {
    ApiError::new(ErrorCode::Unavailable, words)
        .with_retry_after(HOLD_MAX.saturating_mul(2))
        .into()
}

fn model(engine: &Engine, window: Window) -> ChannelListModel {
    ChannelListModel::build(
        engine,
        &ChannelListArgs {
            workspace: ws(),
            window,
            now: crate::channel::Minute::default(),
        },
    )
}

/// Each row as a short line: `# name` for a header, `name` or `  name`
/// (indented) for a channel, `*` after the selected one, `^` after the
/// first of a group.
fn sketch(model: &ChannelListModel) -> Vec<String> {
    model
        .rows
        .as_slice()
        .iter()
        .map(|row| match row {
            ChannelListRow::Category(c) => {
                format!("# {}{}", c.label, if c.first { "^" } else { "" })
            }
            ChannelListRow::Channel(c) => format!(
                "{}{}{}{}",
                if c.indented { "  " } else { "" },
                c.label,
                if c.first_in_group { "^" } else { "" },
                if c.selected { "*" } else { "" },
            ),
        })
        .collect()
}

#[test]
fn uncategorised_channels_come_first_then_each_category_with_its_own() {
    let (mut e, s) = engine();
    let lost = channel("lost", Some("gone"), 5);
    load(
        &mut e,
        &s,
        list(
            vec![
                category("talk", 1),
                category("empty", 2),
                category("work", 0),
            ],
            vec![
                channel("general", None, 0),
                channel("random", Some("talk"), 1),
                channel("memes", Some("talk"), 0),
                channel("tasks", Some("work"), 0),
                lost,
            ],
        ),
    );
    open(&mut e, "memes");
    let m = model(&e, Window::top(50));
    assert_eq!(
        sketch(&m),
        [
            "general^",
            "lost",
            "# work",
            "  tasks^",
            "# talk",
            "  memes^*",
            "  random",
            "# empty",
        ],
        "an unknown category's channel is uncategorised; empty categories show"
    );
    assert_eq!(m.rows.total, 8);
    assert_eq!(m.state, ListState::Ready);
    assert_eq!(m.note, None);
    assert_eq!(m.a11y_label, "Channels");
    assert_eq!(m.a11y_summary, "5 channels in 3 categories");
}

#[test]
fn a_list_with_no_uncategorised_channels_starts_with_a_header() {
    let (mut e, s) = engine();
    load(
        &mut e,
        &s,
        list(
            vec![category("talk", 0)],
            vec![channel("one", Some("talk"), 0)],
        ),
    );
    let m = model(&e, Window::top(50));
    assert_eq!(sketch(&m), ["# talk^", "  one^"]);
    assert_eq!(m.a11y_summary, "1 channel in 1 category");
    let ChannelListRow::Category(header) = &m.rows.as_slice()[0] else {
        panic!("a header")
    };
    assert_eq!(header.channels, 1);
    assert_eq!(header.a11y_label, "talk, category, 1 channel");
}

#[test]
fn each_channel_says_what_it_is() {
    let (mut e, s) = engine();
    let mut secret = channel("secret", None, 1);
    secret.is_private = true;
    let mut news = channel("news", None, 2);
    news.kind = ChannelKind::Announcement;
    news.can_post = false;
    let mut ideas = channel("ideas", None, 3);
    ideas.kind = ChannelKind::Forum;
    let mut board = channel("board", None, 4);
    board.kind = ChannelKind::Announcement;
    board.is_private = true;
    load(
        &mut e,
        &s,
        list(
            vec![],
            vec![channel("general", None, 0), secret, news, ideas, board],
        ),
    );
    let m = model(&e, Window::top(50));
    let said: Vec<(Glyph, &str, bool, bool)> = m
        .rows
        .as_slice()
        .iter()
        .map(|row| match row {
            ChannelListRow::Channel(c) => (c.glyph, c.a11y_label.as_str(), c.private, c.read_only),
            ChannelListRow::Category(_) => panic!("no categories here"),
        })
        .collect();
    assert_eq!(
        said,
        [
            (Glyph::TextChannel, "general, text channel", false, false),
            (
                Glyph::PrivateChannel,
                "secret, private text channel",
                true,
                false
            ),
            (
                Glyph::AnnouncementChannel,
                "news, announcement channel, read only",
                false,
                true
            ),
            (Glyph::ForumChannel, "ideas, forum channel", false, false),
            (
                Glyph::AnnouncementChannel,
                "board, private announcement channel",
                true,
                false
            ),
        ]
    );
}

#[test]
fn ten_thousand_channels_build_only_the_rows_in_view() {
    let (mut e, s) = engine();
    let categories = (0..100).map(|i| category(&format!("k{i:02}"), i)).collect();
    let channels = (0..10_000)
        .map(|i| {
            let k = format!("k{:02}", i / 100);
            channel(&format!("c{i:05}"), Some(k.as_str()), i % 100)
        })
        .collect();
    load(&mut e, &s, list(categories, channels));
    // Row 5,050 is category 50's header (each group: 1 header + 100).
    let m = model(&e, Window::new(5_050, 4));
    assert_eq!(m.rows.total, 10_100);
    assert_eq!(m.rows.start, 5_050);
    assert_eq!(sketch(&m), ["# k50", "  c05000^", "  c05001", "  c05002"]);
    // A huge ask is cut.
    let m = model(&e, Window::new(0, 1_000_000));
    assert_eq!(m.rows.as_slice().len(), Window::MAX_ROWS);
    assert_eq!(m.a11y_summary, "10000 channels in 100 categories");
}

#[test]
fn a_channels_row_is_found_far_from_the_rows_built() {
    let (mut e, s) = engine();
    let channels = (0..1_000)
        .map(|i| channel(&format!("c{i:04}"), None, i))
        .collect();
    load(&mut e, &s, list(Vec::new(), channels));
    let m = model(&e, Window::top(20));
    assert_eq!(m.rows.as_slice().len(), 20, "only the top rows built");
    assert_eq!(channel_row(&e, ws(), id("c0999")), Some(999));
    assert_eq!(channel_row(&e, ws(), id("c0003")), Some(3));
    assert_eq!(channel_row(&e, ws(), id("gone")), None);
}

#[test]
fn before_the_first_answer_there_are_no_rows_and_a_note_says_why() {
    let (mut e, s) = engine();
    let m = model(&e, Window::top(20));
    assert_eq!(m.state, ListState::NotAsked);
    assert_eq!((m.note.as_ref(), m.rows.total), (None, 0));
    assert!(!m.may_create_channels && !m.may_create_categories);

    let fetch = ask(&mut e, ws());
    let m = model(&e, Window::top(20));
    assert_eq!(m.state, ListState::Loading);
    let note = m.note.unwrap();
    assert_eq!(
        (note.text.as_str(), note.tone, note.retry),
        (LOADING, Tone::Neutral, false)
    );
    assert_eq!(m.a11y_summary, LOADING);

    s.say(Event::Reply(fetch, Err(down("The server is down."))));
    e.poll(now());
    let m = model(&e, Window::top(20));
    assert_eq!(m.state, ListState::Failed);
    assert_eq!(
        m.note,
        Some(Note {
            text: LOAD_FAILED.into(),
            detail: Some("The server is down.".into()),
            tone: Tone::Danger,
            retry: true,
        })
    );
    // Retry shows loading again, not the old failure.
    ask(&mut e, ws());
    assert_eq!(model(&e, Window::top(20)).state, ListState::Loading);
}

#[test]
fn a_failed_refresh_keeps_the_rows_and_warns() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], vec![channel("general", None, 0)]));
    let fetch = ask(&mut e, ws());
    let m = model(&e, Window::top(20));
    assert!(m.refreshing);
    assert_eq!((m.state, m.note.as_ref()), (ListState::Ready, None));
    s.say(Event::Reply(fetch, Err(down("Down."))));
    e.poll(now());
    let m = model(&e, Window::top(20));
    assert_eq!(m.state, ListState::Ready);
    assert!(!m.refreshing);
    assert_eq!(sketch(&m), ["general^"]);
    let note = m.note.unwrap();
    assert_eq!(
        (note.text.as_str(), note.tone, note.retry),
        (REFRESH_FAILED, Tone::Warning, true)
    );
}

#[test]
fn an_empty_workspace_says_so_and_offers_what_the_person_may_do() {
    let (mut e, s) = engine();
    load(&mut e, &s, list(vec![], vec![]));
    let m = model(&e, Window::top(20));
    assert_eq!(m.note.as_ref().map(|n| n.text.as_str()), Some(EMPTY));
    assert_eq!(m.a11y_summary, EMPTY);
    // `list` lets the person create channels, not categories.
    assert!(m.may_create_channels);
    assert!(!m.may_create_categories);
    assert_eq!(m.workspace, ws());
    assert_ne!(m.workspace, id("other"));
}
