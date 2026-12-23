//! A new post's choices, a post opened as its thread, and the composer in a forum.

use kizuna_client_core::backend::body::{Mention as FormMention, Span};
use kizuna_client_core::backend::{Formatted, FormattedLine};

use super::*;
use crate::composer::wire;
use crate::forum::Known;
use crate::forum::waiting::cant_edit;

#[test]
fn a_new_post_takes_at_most_five_tags_in_the_forums_order() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());

    let none = NewPostModel::build(&w.engine, &new_post_args(&[]));
    assert_eq!(none.place, "#ideas");
    assert_eq!(none.tags.len(), 6);
    assert!(none.tags.iter().all(|t| !t.on && !t.disabled));

    let five = new_post_args(&["Web", "Design", "Bug", "Docs", "Mobile"]);
    assert_eq!(five.chosen.len(), POST_TAGS_MAX);
    let model = NewPostModel::build(&w.engine, &five);
    let performance = model.tags.iter().find(|t| t.name == "Performance").unwrap();
    assert!(
        !performance.on && performance.disabled,
        "a sixth can't be chosen"
    );
    assert!(model.tags.iter().filter(|t| t.on).all(|t| !t.disabled));
    assert_eq!(
        five.toggled(&w.engine, id("tag-Performance")),
        five.chosen,
        "unchanged"
    );
    assert_eq!(five.toggled(&w.engine, id("tag-Web")).len(), 4, "one off");

    // One chosen was deleted since (a post kept from before): it takes no room.
    let gone = new_post_args(&["Gone", "Web", "Design", "Bug", "Docs"]);
    let model = NewPostModel::build(&w.engine, &gone);
    assert!(model.tags.iter().all(|t| !t.disabled), "four are there");
    let chosen = gone.toggled(&w.engine, id("tag-Mobile"));
    let want = ["Web", "Design", "Bug", "Docs", "Mobile"].map(|n| id(&format!("tag-{n}")));
    assert_eq!(chosen, want);

    let post = five.post(&w.engine, "  Dark mode ").unwrap();
    assert_eq!(post.title, "Dark mode", "trimmed");
    let order: Vec<_> = ["Design", "Bug", "Docs", "Mobile", "Web"]
        .iter()
        .map(|n| id(&format!("tag-{n}")))
        .collect();
    assert_eq!(post.tags, order);

    // The title's rule, in the server's words, before anything is sent.
    assert_eq!(five.post(&w.engine, "   "), Err(post_rules::NO_TITLE));
    let long = "t".repeat(post_rules::POST_TITLE_MAX + 1);
    assert_eq!(five.post(&w.engine, &long), Err(post_rules::TITLE_TOO_LONG));
}

#[test]
fn a_post_opens_as_a_thread_titled_by_it_without_also_send() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let open = ForumModel::build(&w.engine, &args()).cards.rows[0].open;
    let panel_args = PanelArgs {
        open,
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    };
    assert!(PanelModel::topics(&w.engine, &panel_args).contains(&Topic::Forum(ideas())));
    let panel = PanelModel::build(&w.engine, &panel_args);
    assert_eq!(panel.title, "Search as you type");
    assert_eq!(panel.also_send, None, "a forum takes posts only");
    assert!(panel.place_line.contains("#ideas"), "{}", panel.place_line);
    assert!(
        panel.place_line.contains("23 replies"),
        "{}",
        panel.place_line
    );
    let post = panel.post.expect("known");
    assert_eq!(post.title, "Search as you type");
    assert!(post.pinned);
    assert_eq!(post.rights, PostRights::default(), "Noah's, in his forum");
}

fn panel_args(open: crate::threads::ThreadRef) -> PanelArgs {
    PanelArgs {
        open,
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    }
}

#[test]
fn a_posts_thread_keeps_its_head_when_its_forum_shows_others() {
    let mut w = World::new();
    let open = {
        w.load(ForumQuery::first(ideas()), page());
        ForumModel::build(&w.engine, &args()).cards.rows[0].open
    };
    w.handle(Intent::Conversation(ConversationIntent::OpenThread {
        thread: open.thread,
    }));
    // Another filter: the forum shows other posts (none yet).
    let bugs = ForumQuery {
        tags: vec![id("tag-Bug")],
        ..ForumQuery::first(ideas())
    };
    w.ask(bugs);
    let panel = PanelModel::build(&w.engine, &panel_args(open));
    assert_eq!(panel.title, "Search as you type");
    assert!(
        panel.place_line.contains("23 replies"),
        "{}",
        panel.place_line
    );
}

#[test]
fn a_post_not_known_yet_is_headed_post_then_by_its_title() {
    let mut w = World::new();
    let open = crate::threads::ThreadRef {
        thread: id("search"),
        channel: ideas(),
        root: None,
        workspace: Some(ws()),
    };
    w.handle(Intent::Conversation(ConversationIntent::OpenThread {
        thread: open.thread,
    }));
    let panel = PanelModel::build(&w.engine, &panel_args(open));
    assert_eq!((panel.title.as_str(), panel.post), ("Post", None));
    // A thread whose message isn't known is no post.
    let thread = crate::threads::ThreadRef {
        channel: id("general"),
        ..open
    };
    let panel = PanelModel::build(&w.engine, &panel_args(thread));
    assert_eq!(panel.title, "Thread");

    // Its forum's page comes: its title.
    w.load(ForumQuery::first(ideas()), page());
    let panel = PanelModel::build(&w.engine, &panel_args(open));
    assert_eq!(panel.title, "Search as you type");
}

#[test]
fn a_posts_replies_are_the_freshest_known() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let known = w.engine.forums().post(id("search")).unwrap().clone();
    let open = ForumModel::build(&w.engine, &args()).cards.rows[0].open;
    let row = |seq: u64, reply_count: u32| FollowedThread {
        thread: known.thread.clone(),
        reply_count,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![noah()],
        last_message_seq: seq,
        last_read_seq: 0,
        unread: true,
        activity_ms: NOW_MS,
        root: None,
    };
    let mut inbox = |row: FollowedThread| {
        w.handle(Intent::Conversation(
            ConversationIntent::FetchFollowedThreads { workspace: None },
        ));
        let asked = w.script.0.borrow().last_id;
        let page = FollowedThreads {
            threads: vec![row],
            more: false,
            unread_count: 1,
        };
        w.reply(
            asked,
            Ok(Reply::Conversation(ConversationReply::FollowedThreads(
                page,
            ))),
        );
        PanelModel::build(&w.engine, &panel_args(open)).place_line
    };
    let line = inbox(row(known.last_message_seq + 2, 25));
    assert!(line.contains("25 replies"), "the inbox saw more: {line}");
    let line = inbox(row(known.last_message_seq - 1, 21));
    assert!(line.contains("23 replies"), "the post did: {line}");
}

#[test]
fn a_sent_post_is_followed_until_the_server_has_it() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&["Design"]);
    let post = args.post(&w.engine, "Offline mode").unwrap();
    let (local, sent) = w.post(post);
    let sending = NewPostArgs {
        sent: Some(local),
        ..args.clone()
    };
    assert!(NewPostModel::topics(&w.engine, &sending).contains(&Topic::Messages(ideas())));
    let mut memo = Memo::<NewPostModel>::new(&w.engine, sending.clone());
    assert_eq!(memo.model().state, PostState::Sending);
    assert_eq!(
        NewPostModel::build(&w.engine, &args).state,
        PostState::Writing
    );

    w.posted(sent);
    assert_eq!(memo.refresh(&w.engine, &sending), Refresh::Changed);
    assert_eq!(memo.model().state, PostState::Posted);
}

#[test]
fn a_refused_post_says_why_and_goes_again_or_is_discarded() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&[]);
    let (local, sent) = w.post(args.post(&w.engine, "Offline mode").unwrap());
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "You can't post here.").into();
    w.reply(sent, Err(refused));
    let sending = NewPostArgs {
        sent: Some(local),
        ..args
    };
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Failed("You can't post here.".into())
    );
    assert_eq!(
        words::post_failed("You can't post here."),
        "Couldn't post. You can't post here."
    );

    // Try again: on its way again, under the same key.
    w.handle(Intent::RetryMessage { local });
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Sending
    );
    let again = w.script.last_send();
    assert_eq!(again, sent, "the same command, so never posted twice");
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "Still no.").into();
    w.reply(again, Err(refused));

    // Discard: gone; the host writes again (the title and tags are its own).
    w.handle(Intent::DiscardMessage { local });
    assert!(w.engine.messages().outgoing_message(local).is_none());
}

#[test]
fn the_composer_asks_for_a_post_in_a_forum_and_a_reply_in_one() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let in_forum = ComposerArgs {
        workspace: Some(ws()),
        channel: ideas(),
        mode: composer::Mode::Write,
        edit_in: None,
        reply_author: None,
        now: Moment::ZERO,
    };
    assert_eq!(
        ComposerModel::build(&w.engine, &in_forum).placeholder,
        composer::words::WRITE_POST
    );
    let in_post = ComposerArgs {
        channel: id("search"),
        ..in_forum
    };
    assert!(ComposerModel::topics(&w.engine, &in_post).contains(&Topic::Forum(ideas())));
    assert_eq!(
        ComposerModel::build(&w.engine, &in_post).placeholder,
        composer::words::REPLY
    );
}

#[test]
fn a_post_a_moderator_rejected_says_why_and_can_only_be_discarded() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&[]);
    let (local, sent) = w.post(args.post(&w.engine, "Offline mode").unwrap());
    let held = kizuna_client_core::backend::HeldId::from_bytes([7; 16]);
    let reply = MessagingReply::MessageHeld {
        id: held,
        created_at_ms: NOW_MS,
    };
    w.reply(sent, Ok(Reply::Messaging(reply)));
    let sending = NewPostArgs {
        sent: Some(local),
        ..args
    };
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Held
    );

    let decided = kizuna_client_core::backend::HeldMessage {
        id: held,
        workspace: ws(),
        channel: ideas(),
        author: ada(),
        text: None,
        reply_to: None,
        matched: "spam".into(),
        status: kizuna_client_core::backend::HeldStatus::Rejected,
        held_at_ms: NOW_MS,
        decided_by: Some(noah()),
        decided_at_ms: Some(NOW_MS),
        reason: "Off topic.".into(),
        message: None,
    };
    w.say(Push::HeldMessageUpdated(Box::new(decided)));
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Rejected("Off topic.".into()),
        "not Failed: nothing to try again"
    );
    assert_eq!(
        words::post_rejected("Off topic."),
        "A moderator didn't approve this post. Off topic."
    );
    assert_eq!(words::post_rejected(""), words::POST_REJECTED);

    // Discard is all there is.
    w.handle(Intent::DiscardMessage { local });
    assert!(w.engine.messages().outgoing_message(local).is_none());
}

#[test]
fn posts_sent_before_wait_beside_the_form() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&["Design"]);
    let (first, sent) = w.post(args.post(&w.engine, "Offline mode").unwrap());
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "No.").into();
    w.reply(sent, Err(refused));
    let (second, _) = w.post(args.post(&w.engine, "Dark mode").unwrap());

    // The form opened again: both are there, and a new one can be written.
    let model = NewPostModel::build(&w.engine, &args);
    assert_eq!(model.state, PostState::Writing);
    let shown: Vec<_> = model
        .waiting
        .iter()
        .map(|p| (p.local, p.title.as_str(), p.state.clone(), p.cant_edit))
        .collect();
    assert_eq!(
        shown,
        [
            (first, "Offline mode", PostState::Failed("No.".into()), None),
            (second, "Dark mode", PostState::Sending, None),
        ]
    );
    // The one the form follows isn't listed twice.
    let following = NewPostArgs {
        sent: Some(second),
        ..args.clone()
    };
    let model = NewPostModel::build(&w.engine, &following);
    assert_eq!(model.waiting.len(), 1);
    assert_eq!(model.state, PostState::Sending);
    // Another forum's form has none.
    let elsewhere = NewPostArgs {
        forum: id("other"),
        ..args
    };
    assert!(
        NewPostModel::build(&w.engine, &elsewhere)
            .waiting
            .is_empty()
    );
}

#[test]
fn a_refused_post_goes_back_to_the_form_with_its_mentions_but_not_with_files() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let new = new_post_args(&[]).post(&w.engine, "Offline mode").unwrap();
    let group = [
        Span::Mention(FormMention::Role(id("designers"))),
        Span::Mention(FormMention::Here),
    ];
    let formatted = Formatted {
        lines: vec![FormattedLine::paragraph(group.to_vec())],
    };
    let mentions = SendOptions {
        formatted: Some(formatted.clone()),
        ..SendOptions::default()
    };
    let (local, _) = w.post_with(new, mentions);

    let waiting = NewPostModel::build(&w.engine, &new_post_args(&[])).waiting;
    let why: Vec<_> = waiting.iter().map(|p| (p.local, p.cant_edit)).collect();
    assert_eq!(why, [(local, None)]);
    // Its words come back as they were written.
    let names = Known {
        engine: &w.engine,
        workspace: Some(ws()),
    };
    let post = w.engine.messages().outgoing_message(local).unwrap();
    let back = wire::fragment(post.body.form(), &names);
    assert_eq!(wire::formatted(&back), formatted);
    // Files don't.
    let mut with_files = post.clone();
    with_files.options.files.push(id("photo"));
    assert_eq!(cant_edit(&with_files), Some(words::CANT_EDIT));
}

#[test]
fn a_new_post_closed_unsent_comes_back() {
    let mut w = World::new();
    let written = new_post_args(&["Design", "Bug"]);
    let keep = |w: &mut World, args: &NewPostArgs, title: &str| {
        let post = args.kept(title);
        w.handle(Intent::Conversation(ConversationIntent::KeepNewPost {
            forum: ideas(),
            post,
        }));
    };
    keep(&mut w, &written, "Dark mo");
    let (args, title) = NewPostArgs::again(&w.engine, ideas(), Some(ws()));
    assert_eq!((args, title.as_str()), (written.clone(), "Dark mo"));
    // Sent: it goes as it was sent, so nothing of it is kept.
    let (local, _) = w.post(written.post(&w.engine, "Dark mode").unwrap());
    let sent = NewPostArgs {
        sent: Some(local),
        ..written
    };
    keep(&mut w, &sent, "Dark mode");
    let (args, title) = NewPostArgs::again(&w.engine, ideas(), Some(ws()));
    assert_eq!((args, title.as_str()), (new_post_args(&[]), ""));
}
