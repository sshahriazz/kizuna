//! One small entity per topic (C2.2): a poll notifies the watch of each
//! topic it changed and no other, never the session itself; a watch lives
//! as long as someone holds it.

use std::cell::Cell;
use std::rc::Rc;

use super::*;

/// Counts the notifications `entity` gets from now on.
fn notified<T: 'static>(
    entity: &Entity<T>,
    cx: &mut TestAppContext,
) -> (Rc<Cell<usize>>, gpui::Subscription) {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    let sub = cx.update(|cx| cx.observe(entity, move |_, _| counted.set(counted.get() + 1)));
    (count, sub)
}

/// The round trip moving changes the connection only: its watch hears it
/// (at the topic's new revision), the others and the session don't, and
/// views still hear the event.
#[gpui::test]
fn a_poll_notifies_only_the_watches_of_what_it_changed(cx: &mut TestAppContext) {
    let (session, inject) = signed_in(cx);
    settle(cx);
    let watch =
        |topic: Topic, cx: &mut TestAppContext| session.update(cx, |s, cx| s.watch(topic, cx));
    let connection = watch(Topic::Connection, cx);
    assert_eq!(
        watch(Topic::Connection, cx).entity_id(),
        connection.entity_id(),
        "one entity per topic"
    );
    let people = watch(Topic::People, cx);
    let outbox = watch(Topic::Outbox, cx);
    let (heard, _sub) = listen(&session, cx);
    let (c, _c) = notified(&connection, cx);
    let (p, _p) = notified(&people, cx);
    let (o, _o) = notified(&outbox, cx);
    let (s, _s) = notified(&session, cx);

    let rtt = Duration::from_millis(40);
    inject
        .borrow_mut()
        .push(Event::Status(Status::Connected { rtt }));
    poll(&session, cx);

    assert_eq!((c.get(), p.get(), o.get()), (1, 0, 0));
    assert_eq!(s.get(), 0, "the session isn't notified for a topic");
    let (seen, now) = session.read_with(cx, |s, cx| {
        (
            connection.read(cx).revision(),
            s.engine().revision(Topic::Connection),
        )
    });
    assert_eq!(seen, now, "notified at the new revision");
    assert_eq!(
        connection.read_with(cx, |w, _| w.topic()),
        Topic::Connection
    );
    assert!(
        heard
            .borrow()
            .contains(&SessionEvent::Status(Status::Connected { rtt })),
        "events still go out"
    );
}

/// A watch nobody holds goes: the session keeps no strong handle, and
/// forgets the topic once it is dropped.
#[gpui::test]
fn a_watch_nobody_holds_goes(cx: &mut TestAppContext) {
    let (session, inject) = signed_in(cx);
    settle(cx);
    let connection = session.update(cx, |s, cx| s.watch(Topic::Connection, cx));
    let weak = connection.downgrade();
    drop(connection);
    cx.run_until_parked();
    assert!(weak.upgrade().is_none(), "nobody holds it");

    // Notifying it finds it gone and forgets it.
    inject.borrow_mut().push(Event::Status(Status::Connected {
        rtt: Duration::from_millis(41),
    }));
    poll(&session, cx);
    assert_eq!(session.read_with(cx, |s, _| s.watches.len()), 0);

    // Asked for again: a new one, at the topic's revision now.
    let again = session.update(cx, |s, cx| s.watch(Topic::Connection, cx));
    let (seen, now) = session.read_with(cx, |s, cx| {
        (
            again.read(cx).revision(),
            s.engine().revision(Topic::Connection),
        )
    });
    assert_eq!(seen, now);
}

/// A view counting what it heard of the connection.
struct Listener {
    heard: usize,
    observed: Observed,
}

/// Observing a watch nobody holds goes quiet; `observe_topic` holds it
/// with the observation, so the view keeps hearing.
#[gpui::test]
fn observe_topic_holds_the_watch(cx: &mut TestAppContext) {
    let (session, inject) = signed_in(cx);
    settle(cx);
    let move_rtt = |ms: u64, cx: &mut TestAppContext| {
        inject.borrow_mut().push(Event::Status(Status::Connected {
            rtt: Duration::from_millis(ms),
        }));
        poll(&session, cx);
    };

    // The hazard: the watch dropped at once, the observation hears nothing.
    let watch = session.update(cx, |s, cx| s.watch(Topic::Connection, cx));
    let (quiet, _sub) = notified(&watch, cx);
    drop(watch);
    move_rtt(42, cx);
    assert_eq!(quiet.get(), 0, "nobody held it");

    let listener = cx.new(|cx| Listener {
        heard: 0,
        observed: observe_topic(&session, Topic::Connection, cx, |l: &mut Listener, _, _| {
            l.heard += 1;
        }),
    });
    move_rtt(43, cx);
    move_rtt(44, cx);
    assert_eq!(listener.read_with(cx, |l, _| l.heard), 2);
    assert_eq!(
        listener.read_with(cx, |l, _| l.observed.topic()),
        Topic::Connection
    );
}
