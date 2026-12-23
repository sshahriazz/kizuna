//! A load decoding while no view draws it: reported by the sweep, and droppable.

use super::*;

#[test]
fn a_decoding_load_drawn_nowhere_is_reported_and_can_be_dropped() {
    let mut cache: Cache<u32, u32> = Cache::new(limits(100, 100, 100));
    cache.insert(key("slow"), COVER_10, 7);
    cache.insert(key("queued"), COVER_10, 8);
    let Some((started, _, _)) = cache.start_next(&HashSet::new()) else {
        panic!("one starts");
    };
    assert!(
        cache.sweep(now(), NO_HOLD).unseen.is_empty(),
        "drawn in this frame"
    );
    let unseen = cache.sweep(now(), NO_HOLD).unseen;
    assert_eq!(unseen, vec![(started, COVER_10)], "only the one decoding");
    assert_eq!(cache.drop_started(&key("queued"), COVER_10), Some(8));
    assert_eq!(cache.drop_started(&key("slow"), COVER_10), Some(7));
    assert!(cache.drop_started(&key("gone"), COVER_10).is_none());
    decoded(&mut cache, "done", COVER_10, 9, 10);
    assert!(
        cache.drop_started(&key("done"), COVER_10).is_none(),
        "a decoded picture is never dropped as a load"
    );
    assert_eq!(ready_value(cache.lookup(&key("done"), COVER_10)), Some(9));
}
