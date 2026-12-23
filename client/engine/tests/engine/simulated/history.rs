//! Subscriptions and history on the simulation (slices 6.1, 6.2).

use kizuna_client_core::backend::{SOMEONE, messages};
use kizuna_client_engine::{Notice, Outcome, Topic};
use kizuna_client_store::RECENT;

use super::*;

/// The open channel and the 20 most recently opened are subscribed; on
/// every signed-in connection not resumed they are subscribed again (but
/// those the server refused), and authors the server didn't know are
/// asked for again.
#[test]
fn subscriptions_follow_what_is_opened_and_come_back_on_welcome() {
    let (mut h, wire) = signed_in_live();
    let (_, general, random) = team_with_channels(&mut h);
    open(&mut h, general);
    open(&mut h, random);
    // Back to #general: the same set, nothing sent.
    open(&mut h, general);
    assert_eq!(subscribes(&wire), [vec![general], vec![random, general]]);
    for n in 0..RECENT {
        open(&mut h, Id::from_u128(0xc00 + n as u128));
    }
    let last = subscribes(&wire).pop().unwrap();
    assert_eq!(last.len(), RECENT + 1);
    assert!(last.len() <= messages::SUBSCRIBE_MAX);
    assert_eq!(last[0], Id::from_u128(0xc00 + (RECENT as u128 - 1)));
    assert!(
        last.contains(&general) && !last.contains(&random),
        "the least recent goes"
    );

    // Someone the server doesn't know.
    wire.inject([posted(general, 1, 1, "stranger", "hi")]);
    h.poll();
    h.wait(20);
    assert_eq!(h.people().name(person("stranger")), SOMEONE);

    let before = subscribes(&wire).len();
    wire.inject([Event::Welcome(welcome(true))]);
    h.poll();
    let again = subscribes(&wire);
    assert_eq!(again.len(), before + 1, "subscribed again");
    // The made-up channels the server refused were let go (O5).
    assert_eq!(again.last(), Some(&vec![general]));
    let stranger = person("stranger");
    assert_eq!(
        profiles_asked(&wire)
            .iter()
            .filter(|ids| ids.contains(&stranger))
            .count(),
        2,
        "asked for again (with your own profile, on the welcome)"
    );
}

/// Slice 6.2: opening a channel loads its newest page (once) and its
/// authors; scrolling up loads older pages; a reconnect catches up.
#[test]
fn history_loads_page_by_page_and_catches_up() {
    let (mut h, wire) = Wire::live(MockBackend::connected().with_history(500), Some(account()));
    let (_, general, random) = team_with_channels(&mut h);
    h.forget();
    open(&mut h, general);
    let w = h.messages().window(general).unwrap();
    assert!(!w.is_loaded() && w.loading_newer());
    h.wait(20);
    assert_eq!(loaded(&h, general), (381, 500, 120));
    assert_eq!(history_asked(&wire), [HistoryAnchor::Latest]);
    assert!(h.heard(Topic::Messages(general)) > 0);
    assert!(
        !h.notices
            .iter()
            .any(|n| matches!(n, Notice::Arrived { channel, .. } if *channel == general)),
        "a page is no notice"
    );
    // The authors are asked for, and named.
    h.wait(20);
    assert!(!profiles_asked(&wire).is_empty());
    let author = h.messages().get(general)[0].author_id;
    assert_ne!(h.people().name(author), SOMEONE);

    // Scrolling up: one page at a time.
    let older = Intent::LoadOlder { channel: general };
    assert_eq!(h.handle(older.clone()), Outcome::Done);
    assert_eq!(h.handle(older), Outcome::Unchanged);
    h.wait(20);
    assert_eq!(loaded(&h, general), (261, 500, 240));
    // Another channel and back: kept, nothing asked again.
    open(&mut h, random);
    open(&mut h, general);
    h.wait(20);
    assert_eq!(history_asked(&wire).len(), 3, "#random's newest only");
    assert_eq!(loaded(&h, general).2, 240);

    // A reconnect: one resync from where each window is; nothing came
    // meanwhile, so no page.
    wire.inject([Event::Welcome(welcome(true))]);
    h.poll();
    h.wait(20);
    let resynced = wire.sent().into_iter().any(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchChannelDeltas { cursors })
            if cursors.iter().any(|c| c.channel == general && c.last_seq == 500 && c.open))
    });
    assert!(resynced, "a resync from #general's newest");
    let asked = history_asked(&wire);
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert_eq!(loaded(&h, general), (261, 500, 240));
    assert!(h.messages().window(general).unwrap().at_latest());
    // Nothing more to jump to.
    assert_eq!(
        h.handle(Intent::JumpToPresent { channel: general }),
        Outcome::Unchanged
    );
}

/// S15: jumping to a message (a search result) loads the page around it
/// in place of the window, once; a message already loaded is shown where
/// it is.
#[test]
fn jumping_to_a_message_loads_the_page_around_it() {
    let (mut h, wire) = Wire::live(MockBackend::connected().with_history(500), Some(account()));
    let (_, general, _) = team_with_channels(&mut h);
    open(&mut h, general);
    h.wait(20);
    let message = |h: &Host, seq: u64| {
        h.messages()
            .get(general)
            .iter()
            .find(|m| m.seq == seq)
            .map(|m| m.id)
            .unwrap()
    };
    let target = message(&h, 400);
    // Loaded: nothing to ask.
    let jump = Intent::JumpToMessage {
        channel: general,
        message: target,
    };
    assert_eq!(h.handle(jump.clone()), Outcome::Unchanged);
    // Scrolled up three pages: the newest page is let go.
    for _ in 0..3 {
        assert_eq!(
            h.handle(Intent::LoadOlder { channel: general }),
            Outcome::Done
        );
        h.wait(20);
    }
    assert_eq!(loaded(&h, general), (21, 380, 360));
    assert_eq!(h.handle(jump.clone()), Outcome::Done);
    assert_eq!(h.handle(jump.clone()), Outcome::Unchanged, "on its way");
    assert!(h.messages().window(general).unwrap().jumping());
    h.wait(20);
    assert_eq!(loaded(&h, general), (340, 459, 120));
    assert_eq!(
        history_asked(&wire).last(),
        Some(&HistoryAnchor::AroundId(target))
    );
    let w = h.messages().window(general).unwrap();
    assert!(!w.jumping() && !w.at_latest());
    assert_eq!(h.handle(jump), Outcome::Unchanged, "there now");

    // A jump called off before its page comes: the page leaves the window.
    let far = Intent::JumpToMessage {
        channel: general,
        message: message(&h, 360),
    };
    let stop = Intent::StopJumping { channel: general };
    assert_eq!(h.handle(stop.clone()), Outcome::Unchanged, "no jump on");
    let before = loaded(&h, general);
    assert_eq!(
        h.handle(Intent::JumpToPresent { channel: general }),
        Outcome::Done
    );
    h.wait(20);
    let present = loaded(&h, general);
    assert_ne!(present, before);
    assert_eq!(h.handle(far), Outcome::Done);
    assert_eq!(h.handle(stop), Outcome::Done);
    h.wait(20);
    assert_eq!(loaded(&h, general), present);
}
