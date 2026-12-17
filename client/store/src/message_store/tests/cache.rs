//! The windows kept between runs (O5): a window's newest page, taken back
//! by a store that knows nothing yet, loaded and at the newest, its run
//! ending where the page did (the resync's cursor); a channel out of
//! sight leaves them.

use super::*;

#[test]
fn a_window_kept_comes_back_loaded_at_the_newest_for_a_resync() {
    let general = Channel {
        name: "general",
        last: 300,
    };
    let (mut s, mut next_id) = opened(&general);
    // Two pages loaded: only the newest is kept.
    s.want_older(ch("general"));
    serve(&mut s, &general, &mut next_id);
    assert_eq!(s.get(ch("general")).len(), 2 * PAGE);
    s.opened(ch("random"));
    s.opened(ch("general"));
    let page = s.snapshot(ch("general")).expect("loaded, at the newest");
    assert_eq!(page.messages.len(), PAGE, "the newest page only");
    assert_eq!(page.messages.last().map(|m| m.seq), Some(300));
    assert!(page.more_before && !page.more_after);
    assert_eq!(page.last_seq, 300);
    assert_eq!(s.snapshot(ch("random")), None, "nothing loaded there");

    let mut next = Messages::default();
    let opened = s.opened_channels().to_vec();
    let filled = next.restore(&opened, vec![(ch("general"), page)]);
    assert_eq!(filled, [ch("general")]);
    assert_eq!(next.open(), Some(ch("general")));
    assert_eq!(next.wanted(), [ch("general"), ch("random")]);
    let w = window(&next, "general");
    assert!(w.is_loaded() && w.at_latest() && w.more_before());
    assert_eq!(span(&next, "general"), (301 - PAGE as u64, 300, PAGE));
    // #random had no page kept: its newest is wanted, as on opening.
    let pages: Vec<ChannelId> = next.take_pages().into_iter().map(|(c, ..)| c).collect();
    assert_eq!(pages, [ch("random")], "#general is loaded");
    assert!(!window(&next, "random").is_loaded());
    let cursors = next.resync_cursors();
    assert_eq!(cursors.len(), 1);
    assert_eq!(
        (cursors[0].channel, cursors[0].last_seq),
        (ch("general"), 300)
    );
}

#[test]
fn only_a_store_with_nothing_open_takes_what_was_kept() {
    let general = Channel {
        name: "general",
        last: 3,
    };
    let (s, _) = opened(&general);
    let page = s.snapshot(ch("general")).unwrap();
    let (mut busy, _) = opened(&Channel {
        name: "design",
        last: 1,
    });
    assert!(
        busy.restore(&[ch("general")], vec![(ch("general"), page.clone())])
            .is_empty()
    );
    assert_eq!(busy.open(), Some(ch("design")));
    // A page for a channel not among the opened is left out.
    let mut fresh = Messages::default();
    assert!(fresh.restore(&[], vec![(ch("general"), page)]).is_empty());
    assert!(fresh.window(ch("general")).is_none());
}

#[test]
fn a_window_scrolled_back_isn_t_kept() {
    let general = Channel {
        name: "general",
        last: 400,
    };
    let (mut s, mut next) = opened(&general);
    for _ in 0..3 {
        s.want_older(ch("general"));
        serve(&mut s, &general, &mut next);
    }
    assert!(
        !window(&s, "general").at_latest(),
        "past KEEP: the newest dropped"
    );
    assert_eq!(s.snapshot(ch("general")), None);
}

#[test]
fn a_channel_out_of_sight_leaves_the_windows_and_the_opened() {
    let general = Channel {
        name: "general",
        last: 3,
    };
    let (mut s, _) = opened(&general);
    s.opened(ch("random"));
    s.take_changed();
    assert!(s.forget_channels(&[ch("general"), ch("never-opened")]));
    assert_eq!(s.opened_channels(), [ch("random")]);
    assert!(s.window(ch("general")).is_none());
    assert_eq!(s.snapshot(ch("general")), None);
    assert!(s.take_changed().contains_key(&ch("general")), "said");
    assert!(!s.forget_channels(&[ch("general")]), "gone already");
}
