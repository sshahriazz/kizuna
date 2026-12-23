//! The link book: readers wait for links, run-out links count as missing, a turned-away
//! link is asked for anew, a stopped reader stops waiting, and a failed read is revived by a
//! new link or the connection back.

use super::*;

const CAT: &str = "/v1/media/files/cat?token=t";

fn put(book: &LinkBook, file: AttachmentId, entry: Entry) {
    if let Ok(mut pages) = book.pages.lock() {
        pages.links.insert(file, entry);
    }
    book.changed.notify_all();
}

fn link(path: &str, good_for: Duration) -> Entry {
    Entry::Link {
        path: path.to_owned(),
        until: Instant::now() + good_for,
    }
}

fn soon(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

#[test]
fn a_reader_waits_for_its_link_or_its_refusal() {
    let book = Arc::new(LinkBook::default());
    let (cat, dog) = (AttachmentId::from_u128(1), AttachmentId::from_u128(2));
    let theirs = Arc::clone(&book);
    let waiting =
        std::thread::spawn(move || theirs.wait(cat, None, soon(5000), &AtomicBool::new(false)));
    std::thread::sleep(Duration::from_millis(20));
    put(&book, cat, link(CAT, Duration::from_secs(60)));
    put(&book, dog, Entry::Refused);
    assert_eq!(waiting.join().ok(), Some(Ok(CAT.to_owned())));
    let go = AtomicBool::new(false);
    assert_eq!(
        book.wait(dog, None, Instant::now(), &go),
        Err(ReadFailure::Refused)
    );
    let none = AttachmentId::from_u128(3);
    assert_eq!(
        book.wait(none, None, Instant::now(), &go),
        Err(ReadFailure::Unreachable)
    );
    assert_eq!(format!("{book:?}"), "LinkBook(..)", "tokens never shown");
}

#[test]
fn a_link_that_ran_out_counts_as_missing_and_is_asked_for() {
    let book = LinkBook::default();
    let cat = AttachmentId::from_u128(1);
    put(&book, cat, link(CAT, Duration::ZERO));
    let go = AtomicBool::new(false);
    assert_eq!(
        book.wait(cat, None, soon(30), &go),
        Err(ReadFailure::Unreachable),
        "never read with a link past its time"
    );
    assert_eq!(book.take_needs().get(&cat), Some(&Need::Link));
    assert!(book.take_needs().is_empty(), "taken once");
}

#[test]
fn a_turned_away_link_is_asked_for_anew_and_the_new_one_read() {
    let book = Arc::new(LinkBook::default());
    let cat = AttachmentId::from_u128(1);
    put(&book, cat, link(CAT, Duration::from_secs(60)));
    let theirs = Arc::clone(&book);
    let waiting = std::thread::spawn(move || {
        theirs.wait(cat, Some(CAT), soon(5000), &AtomicBool::new(false))
    });
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(book.take_needs().get(&cat), Some(&Need::TurnedAway));
    let renewed = "/v1/media/files/cat?token=u";
    put(&book, cat, link(renewed, Duration::from_secs(60)));
    assert_eq!(waiting.join().ok(), Some(Ok(renewed.to_owned())));
}

#[test]
fn a_stopped_reader_stops_waiting() {
    let book = Arc::new(LinkBook::default());
    let cat = AttachmentId::from_u128(1);
    let stop = Arc::new(AtomicBool::new(false));
    let (theirs, their_stop) = (Arc::clone(&book), Arc::clone(&stop));
    let began = Instant::now();
    let waiting = std::thread::spawn(move || theirs.wait(cat, None, soon(5000), &their_stop));
    std::thread::sleep(Duration::from_millis(20));
    stop.store(true, Ordering::Relaxed);
    assert_eq!(waiting.join().ok(), Some(Err(ReadFailure::Unreachable)));
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "it didn't wait it out"
    );
}

#[test]
fn a_failed_read_is_revived_by_a_new_link_or_the_connection_back() {
    let book = LinkBook::default();
    let (cat, dog) = (AttachmentId::from_u128(1), AttachmentId::from_u128(2));
    let (cats, dogs) = (book.revival(cat), book.revival(dog));
    let go = AtomicBool::new(false);
    book.failed(cat);
    book.failed(dog);
    let links = |entries: &[(AttachmentId, &str)]| {
        entries
            .iter()
            .map(|(file, path)| (*file, link(path, Duration::from_secs(60))))
            .collect::<BTreeMap<_, _>>()
    };

    // A link for the cat: it alone is revived, once.
    assert!(book.replace(links(&[(cat, CAT)])));
    assert_eq!(cats.load(Ordering::Relaxed), 1);
    assert_eq!(dogs.load(Ordering::Relaxed), 0);
    assert!(
        !book.replace(links(&[(cat, CAT)])),
        "the same link again revives nothing"
    );
    assert_eq!(
        book.wait(cat, None, Instant::now(), &go),
        Ok(CAT.to_owned())
    );

    // The connection back: the dog, still failed, is revived; nothing is left to revive.
    assert!(book.revive_all());
    assert_eq!(dogs.load(Ordering::Relaxed), 1);
    assert!(!book.revive_all());

    // A count no picture holds goes, and its failure with it.
    drop(dogs);
    book.failed(dog);
    assert!(!book.replace(links(&[(cat, CAT), (dog, "/v1/media/files/dog?token=t")])));
    assert!(!book.revive_all());
}
