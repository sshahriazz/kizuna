//! When a forum's tags can be set, scripted: only while connected, and once this connection has
//! said what they are (a page, or a resumed session's replay all in). Else nothing is sent or
//! queued: an old list would delete a tag someone else added meanwhile.

use kizuna_client_core::backend::{ForumQuery, ForumTags, SessionStart, TagDraft};
use kizuna_client_engine::{TAGS_OFFLINE, TAGS_UNSURE};

use super::forum_refetch::{fetches, forum, loaded, post, say_page, tags};
use super::*;

/// The forum open, its first page in.
fn open() -> (Engine, Script) {
    let (mut e, script) = loaded(&ForumQuery::first(forum()), vec![post("a", 50, &[])]);
    assert_eq!(
        save(&mut e, 2),
        refused(TAGS_UNSURE),
        "changes aren't heard"
    );
    e.handle(Intent::OpenChannel { channel: forum() }, at(2));
    again(&mut e, &script);
    (e, script)
}

/// Its first page asked for, and answered.
fn again(e: &mut Engine, script: &Script) {
    let query = ForumQuery::first(forum());
    let ask = conversation(ConversationIntent::FetchForumPosts { query });
    e.handle(ask, at(2));
    answered(e, script);
}

/// The page on its way is answered: "bug" and "idea".
fn answered(e: &mut Engine, script: &Script) {
    let (asked, _) = fetches(script).pop().expect("the first page asked for");
    say_page(script, asked, vec![post("a", 50, &[])], &["bug", "idea"]);
    e.poll(at(3));
}

/// Save, with one tag; what came of it.
fn save(e: &mut Engine, now: u64) -> Outcome {
    let tags = vec![TagDraft {
        id: None,
        name: "Docs".into(),
        emoji: String::new(),
    }];
    let set = ConversationIntent::SetForumTags {
        forum: forum(),
        tags,
    };
    e.handle(conversation(set), at(now))
}

fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.into()))
}

fn goes(e: &mut Engine) -> bool {
    matches!(save(e, 9), Outcome::Sent(_))
}

fn drops(e: &mut Engine, script: &Script) {
    script.say(Event::Status(Status::Offline));
    e.poll(at(4));
}

fn back(e: &mut Engine, script: &Script, start: SessionStart) {
    let mut info = welcome(true);
    info.start = start;
    script.say(Event::Welcome(info));
    script.say(Event::Status(connected()));
    e.poll(at(5));
}

fn set_tags_sent(script: &Script) -> bool {
    script.take_sent().iter().any(|(_, c)| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::SetForumTags { .. })
        )
    })
}

#[test]
fn offline_they_are_refused_and_nothing_waits() {
    let (mut e, script) = open();
    assert!(goes(&mut e));
    assert!(set_tags_sent(&script));
    drops(&mut e, &script);
    assert_eq!(save(&mut e, 4), refused(TAGS_OFFLINE));
    assert!(!set_tags_sent(&script));
}

#[test]
fn resumed_they_wait_for_the_replays_end() {
    let (mut e, script) = open();
    drops(&mut e, &script);
    back(&mut e, &script, SessionStart::Resumed);
    assert_eq!(save(&mut e, 5), refused(TAGS_UNSURE), "still replaying");
    // Dropped again before its end, and back.
    drops(&mut e, &script);
    assert_eq!(save(&mut e, 5), refused(TAGS_OFFLINE));
    back(&mut e, &script, SessionStart::Resumed);
    script.say(Event::Pushed(Push::ForumTagsUpdated(ForumTags {
        forum: forum(),
        tags: tags(&["bug", "idea", "urgent"]),
    })));
    e.poll(at(6));
    assert_eq!(save(&mut e, 6), refused(TAGS_UNSURE), "still replaying");
    script.say(Event::Replayed);
    let topics = e.poll(at(7)).topics;
    assert_eq!(topics, [Topic::Forum(forum())], "a dialog waiting hears it");
    assert!(!set_tags_sent(&script));
    assert_eq!(e.forums().tags(forum()).len(), 3, "every change is in");
    assert!(goes(&mut e));
}

#[test]
fn a_new_session_waits_for_a_page() {
    for start in [SessionStart::New, SessionStart::Resync] {
        let (mut e, script) = open();
        drops(&mut e, &script);
        back(&mut e, &script, start);
        script.say(Event::Replayed);
        e.poll(at(6));
        assert_eq!(save(&mut e, 6), refused(TAGS_UNSURE), "{start:?}");
        answered(&mut e, &script);
        assert!(goes(&mut e), "{start:?}");
    }
}

#[test]
fn a_page_that_fails_says_nothing_of_the_tags() {
    let (mut e, script) = open();
    drops(&mut e, &script);
    back(&mut e, &script, SessionStart::Resync);
    let (asked, _) = fetches(&script).pop().unwrap();
    let no = kizuna_client_core::backend::ApiError::new(
        kizuna_client_core::backend::ErrorCode::Forbidden,
        "No.",
    );
    script.say(Event::Reply(asked, Err(no.into())));
    e.poll(at(6));
    assert_eq!(save(&mut e, 6), refused(TAGS_UNSURE));
    again(&mut e, &script);
    assert!(goes(&mut e));
}

/// The server skipped pushes on an open connection: one may have been the tags'.
#[test]
fn pushes_left_out_wait_for_a_page() {
    let (mut e, script) = open();
    back(&mut e, &script, SessionStart::New);
    answered(&mut e, &script);
    assert!(goes(&mut e));
    script.say(Event::Resync);
    e.poll(at(6));
    assert_eq!(save(&mut e, 4), refused(TAGS_UNSURE));
    answered(&mut e, &script);
    assert!(goes(&mut e));
}

/// So many channels were opened since that the forum's changes stopped coming.
#[test]
fn a_forum_no_longer_heard_waits_for_a_page() {
    let (mut e, script) = open();
    for n in 0..30 {
        let channel = ch(&format!("other-{n}"));
        e.handle(Intent::OpenChannel { channel }, at(4));
    }
    e.handle(Intent::OpenChannel { channel: forum() }, at(5));
    assert_eq!(save(&mut e, 5), refused(TAGS_UNSURE));
    again(&mut e, &script);
    assert!(goes(&mut e));
    assert_eq!(
        e.can_set_forum_tags(ch("gone")),
        Err(Refusal::Invalid(limits::NO_SUCH_FORUM.into()))
    );
}
