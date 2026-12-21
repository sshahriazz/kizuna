//! The rows' motion as plain state, at plain timestamps: the failed fill and Try again, the sent
//! check and the fresh tint, the `line-sent` edge, row 30's quiet rule and the arrival window,
//! a jumbo emoji playing once, and changes made while a row isn't drawn taken settled.

use std::time::{Duration, Instant};

use gpui::SharedString;
use kizuna_client_view::channel::{RowKey, SendState};
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::message::RowTint;
use kizuna_ui_kit::theme::Motion;
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

use super::cache::PreparedChip;
use super::message::{RowFill, look};
use super::motion::{Arrival, Fills, RowMotion, Shape};
use super::views::RowViews;

fn motion() -> Motion {
    Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0).motion
}

fn chip(emoji: &str, count: u32, mine: bool) -> PreparedChip {
    PreparedChip {
        emoji: SharedString::from(emoji.to_owned()),
        name: SharedString::from(emoji.to_owned()),
        counted: (SharedString::default(), SharedString::default()),
        count,
        mine,
        toggles: true,
    }
}

fn shape<'a>(state: &'a SendState, chips: &'a [PreparedChip]) -> Shape<'a> {
    Shape {
        state,
        chips,
        jumbo: 0,
    }
}

fn failed() -> SendState {
    SendState::Failed { why: String::new() }
}

fn arrival(at: Instant, yours: bool) -> Arrival {
    Arrival {
        at,
        yours,
        tinted: true,
        until: at + Duration::from_secs(1),
    }
}

#[test]
fn a_failed_send_turns_to_the_danger_fill_and_try_again_turns_it_back() {
    let m = motion();
    let small = m.duration.small.enter;
    let t0 = Instant::now();
    let row = RowMotion::new(shape(&SendState::Sending, &[]), None, t0);
    assert_eq!(
        row.fills_at(&m, t0, false).fresh,
        1.0,
        "held while on its way"
    );

    row.changed(shape(&failed(), &[]), t0, true);
    assert_eq!(
        row.fills_at(&m, t0, false).failed,
        0.0,
        "it turns from here"
    );
    let half = row.fills_at(&m, t0 + small / 2, false).failed;
    assert!(half > 0.0 && half < 1.0, "turning: {half}");
    assert_eq!(row.fills_at(&m, t0 + small, false).failed, 1.0);

    // Try again: back to the fresh tint, held.
    let t1 = t0 + Duration::from_secs(5);
    row.changed(shape(&SendState::Sending, &[]), t1, true);
    let back = row.fills_at(&m, t1, false);
    assert_eq!(back.fresh, 1.0, "the fresh tint again");
    assert_eq!(back.failed, 1.0, "turning back from failed");
    assert_eq!(row.fills_at(&m, t1 + small, false).failed, 0.0);
}

#[test]
fn under_reduce_motion_and_off_screen_the_danger_fill_is_there_at_once() {
    let m = motion();
    let t0 = Instant::now();
    let reduced = RowMotion::new(shape(&SendState::Sending, &[]), None, t0);
    reduced.changed(shape(&failed(), &[]), t0, true);
    assert_eq!(reduced.fills_at(&m, t0, true).failed, 1.0);

    let away = RowMotion::new(shape(&SendState::Sending, &[]), None, t0);
    away.changed(shape(&failed(), &[]), t0, false);
    assert_eq!(
        away.fills_at(&m, t0, false).failed,
        1.0,
        "nothing turns later"
    );
}

#[test]
fn sent_the_check_grows_once_and_the_tint_settles_after_the_fade_in() {
    let m = motion();
    let (arrive, settle) = (m.duration.arrive.enter, m.duration.settle.enter);
    let t0 = Instant::now();
    let row = RowMotion::new(shape(&SendState::Sending, &[]), None, t0);
    let sent = t0 + arrive / 4;
    row.changed(shape(&SendState::Sent, &[]), sent, true);
    assert_eq!(row.check().plays(), 1, "the check grows in once");
    assert_eq!(
        row.fills_at(&m, sent, false).fresh,
        1.0,
        "held until the fade-in ends"
    );
    let from = t0 + arrive;
    assert_eq!(
        row.fills_at(&m, from, false).fresh,
        1.0,
        "settling from here"
    );
    let half = row.fills_at(&m, from + settle / 2, false).fresh;
    assert!(half > 0.0 && half < 1.0, "settling: {half}");
    assert_eq!(row.fills_at(&m, from + settle, false).fresh, 0.0);
    row.changed(shape(&SendState::Sent, &[]), from + settle, true);
    assert_eq!(row.check().plays(), 1, "never again");
}

#[test]
fn sent_while_off_screen_the_check_is_there_and_the_tint_gone() {
    let m = motion();
    let t0 = Instant::now();
    let row = RowMotion::new(shape(&SendState::Sending, &[]), None, t0);
    row.changed(shape(&SendState::Sent, &[]), t0, false);
    assert_eq!(row.check().plays(), 0, "nothing plays");
    assert_eq!(row.fills_at(&m, t0, false).fresh, 0.0, "no tint to settle");
}

#[test]
fn the_sent_edge_stands_in_for_the_fresh_tint_on_your_messages() {
    let rest = RowTint::Rest;
    let fills = |fresh: f32| {
        Some(Fills {
            fresh,
            failed: 0.0,
            jump: 0.0,
        })
    };
    let sending = SendState::Sending;
    let sent = SendState::Sent;
    // Where the identity has the edge: yours carries it, full while pending, settling to the
    // subtle edge it keeps once sent; no fresh fill.
    assert_eq!(
        look(rest, &sending, true, fills(1.0), true),
        RowFill {
            tint: rest,
            blend: None,
            edge: Some(1.0),
        }
    );
    assert_eq!(look(rest, &sent, true, fills(0.4), true).edge, Some(0.4));
    assert_eq!(look(rest, &sent, true, fills(0.0), true).edge, Some(0.0));
    assert_eq!(look(rest, &sent, true, None, true).edge, Some(0.0));
    assert_eq!(look(rest, &sending, true, None, true).tint, rest);
    // Someone else's has no edge, and takes the fresh tint.
    let theirs = look(rest, &SendState::Posted, false, fills(1.0), true);
    assert_eq!(theirs.edge, None);
    assert_eq!(theirs.blend, Some((RowTint::Pending, 0.0)));
    // Without the edge: the fresh fill.
    let plain = look(rest, &sending, true, fills(1.0), false);
    assert_eq!(plain.edge, None);
    assert_eq!(plain.blend, Some((RowTint::Pending, 0.0)));
    assert_eq!(
        look(rest, &sending, true, None, false).tint,
        RowTint::Pending
    );
}

#[test]
fn a_busy_channel_stays_calm_and_late_arrivals_are_simply_there() {
    let m = motion();
    let quiet = m.rules.arrival_tint_quiet;
    let window = Duration::from_millis(400);
    let t0 = Instant::now();
    let mut views = RowViews::default();
    let tinted = |views: &RowViews, day: i64| {
        views
            .arrival(&RowKey::Day(day))
            .map(|a| a.tinted)
            .expect("waiting to draw")
    };
    views.arrived([(RowKey::Day(1), false)], t0, quiet, true, window);
    assert!(tinted(&views, 1), "the first comes in tinted");
    let soon = t0 + quiet / 2;
    views.arrived(
        [(RowKey::Day(2), false), (RowKey::Day(3), true)],
        soon,
        quiet,
        true,
        window,
    );
    assert!(!tinted(&views, 2), "another within the quiet time: no tint");
    assert!(tinted(&views, 3), "yours always");
    views.arrived([(RowKey::Day(4), false)], soon + quiet, quiet, true, window);
    assert!(tinted(&views, 4), "after a quiet time, tinted again");
    views.arrived([(RowKey::Day(5), true)], soon + quiet, quiet, false, window);
    assert!(!tinted(&views, 5), "reduce motion: none");

    // Not drawn within the window: dropped, so nothing plays when it is.
    let late = soon + quiet + window + Duration::from_millis(1);
    views.arrived([(RowKey::Day(6), false)], late, quiet, true, window);
    assert!(views.arrival(&RowKey::Day(1)).is_none());
    assert!(views.arrival(&RowKey::Day(4)).is_none());
    assert!(views.arrival(&RowKey::Day(6)).is_some());
}

#[test]
fn a_jumbo_emoji_plays_once_as_its_message_arrives() {
    let t0 = Instant::now();
    let posted = SendState::Posted;
    let jumbo = Shape {
        state: &posted,
        chips: &[],
        jumbo: 2,
    };
    let arrived = RowMotion::new(jumbo, Some(arrival(t0, false)), t0);
    assert!(
        arrived.jumbo().iter().all(|p| p.is_asked()),
        "each plays once"
    );
    let there = RowMotion::new(jumbo, None, t0);
    assert_eq!(there.jumbo().len(), 2);
    assert!(
        there.jumbo().iter().all(|p| !p.is_asked()),
        "history, or a row scrolled back: still"
    );
    there.changed(jumbo, t0, true);
    assert!(
        there.jumbo().iter().all(|p| !p.is_asked()),
        "a change plays nothing"
    );
}

#[test]
fn reactions_move_on_screen_and_are_simply_there_off_screen() {
    let m = motion();
    let t0 = Instant::now();
    let posted = SendState::Posted;
    let before = [chip("👍", 1, false)];
    let after = [chip("🎉", 1, false)];

    let live = RowMotion::new(shape(&posted, &before), None, t0);
    live.changed(shape(&posted, &after), t0, true);
    {
        let chips = live.chips(&m, t0, false);
        assert_eq!(chips.len(), 2, "the new chip, and the old one fading out");
        assert!(
            chips[0].motion.playback().is_asked(),
            "someone else's new chip plays"
        );
        assert!(chips[1].leaving());
    }
    let ended = t0 + Duration::from_secs(1);
    assert_eq!(
        live.chips(&m, ended, false).len(),
        1,
        "gone once its fade ends"
    );

    let reduced = RowMotion::new(shape(&posted, &before), None, t0);
    reduced.changed(shape(&posted, &after), t0, true);
    assert_eq!(
        reduced.chips(&m, t0, true).len(),
        1,
        "gone at once under reduce motion"
    );

    // Changed while the row wasn't drawn: as it now is, nothing to play or fade.
    let away = RowMotion::new(shape(&posted, &before), None, t0);
    away.you_reacted("🎉".into());
    let yours = [chip("🎉", 1, true)];
    away.changed(shape(&posted, &yours), t0, false);
    let chips = away.chips(&m, t0, false);
    assert_eq!(chips.len(), 1);
    assert!(!chips[0].leaving());
    assert!(!chips[0].motion.playback().is_asked(), "no pop and no play");
}
