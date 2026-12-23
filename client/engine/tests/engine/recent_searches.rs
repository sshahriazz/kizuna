//! The person's recent searches (G58): this device's, never sent; kept with the person's
//! snapshots, shown again by the next run; wiped when they sign out, and never another
//! person's.

use kizuna_client_engine::{Intent, Outcome, Topic};
use kizuna_client_store::RECENT_SEARCHES_MAX;

use crate::kept_outbox::Disk;
use crate::support::*;

const WALL: i64 = 1_800_000_000_000;

fn run(who: StoredSession, disk: &Disk) -> (Engine, Script) {
    let script = Script::run(Status::Offline, 1);
    let mut e = Engine::new(Box::new(script.clone()), Mode::Live { account: Some(who) });
    e.poll(at(0));
    assert!(e.open_local(Box::new(disk.clone()), WALL, at(0)));
    (e, script)
}

fn search(e: &mut Engine, words: &str) -> Outcome {
    e.handle(
        Intent::RememberSearch {
            words: words.into(),
        },
        at(1),
    )
}

#[test]
fn they_come_back_with_the_next_run_and_go_at_sign_out() {
    let disk = Disk::default();
    let (mut e, script) = run(account(), &disk);
    assert_eq!(search(&mut e, "rail spacing"), Outcome::Done);
    assert_eq!(search(&mut e, "rail spacing"), Outcome::Unchanged);
    assert_eq!(search(&mut e, " from:@mei "), Outcome::Done);
    assert_eq!(e.poll(at(1)).topics, [Topic::RecentSearches]);
    assert!(script.take_sent().is_empty(), "the server never hears them");
    e.keep_snapshots_now();

    let (mut e, _) = run(account(), &disk);
    assert_eq!(e.recent_searches().list(), ["from:@mei", "rail spacing"]);
    assert!(e.poll(at(1)).topics.contains(&Topic::RecentSearches));
    e.handle(Intent::SignOut, at(2));
    assert!(e.recent_searches().list().is_empty());
    assert!(e.poll(at(2)).topics.contains(&Topic::RecentSearches));
    assert!(disk.wiped());
    assert_eq!(search(&mut e, "nobody's"), Outcome::Unchanged);
}

#[test]
fn another_persons_are_never_shown() {
    let disk = Disk::default();
    let (mut e, _) = run(account(), &disk);
    for n in 0..=RECENT_SEARCHES_MAX {
        search(&mut e, &format!("search {n}"));
    }
    e.keep_snapshots_now();
    let mut other = account();
    other.principal.id = "00000000-0000-7000-8000-0000000000ff".into();
    let (e, _) = run(other, &disk);
    assert!(e.recent_searches().list().is_empty());
}
