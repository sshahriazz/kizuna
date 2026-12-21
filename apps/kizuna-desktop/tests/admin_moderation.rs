//! Workspace settings' moderation and invites, and Discover's join, headless (S18's review):
//! Revoke waits in its alert; a failed join says why with Try again; a failed automod save
//! keeps the edits (and a change pushed meanwhile doesn't overwrite them); Approve and Reject
//! ask with an optional reason, wait for their answer, say it, and focus the next line.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, AutomodRules, DiscoverListing, HeldMessage, HeldPage,
    HeldStatus, Invite, MessagingCommand, WorkspaceCategory, WorkspacePreview,
};
use kizuna_desktop::shell::Place;
use kizuna_feature_admin::Page;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, MessagingReply, Push, Reply,
};
use support::admin::{Pick, answer, outline, press, refuse, settings, tab_to, tab_until};
use support::world::{id, shell, shell_window};
use support::{activate, poke, snapshot};

#[gpui::test]
fn revoking_an_invite_waits_in_its_alert(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Invites, cx);
    let fetch: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }));
    let invite = Invite {
        code: "ABCDEFGHJKMN".into(),
        workspace_id: id("acme"),
        created_by: id("ada"),
        created_by_name: "Ada".into(),
        uses: 1,
        max_uses: None,
        expires_at_ms: None,
        created_at_ms: 1,
        revoked: false,
    };
    answer(
        &server,
        &session,
        fetch,
        Reply::Directory(DirectoryReply::Invites(vec![invite.clone()])),
        cx,
    );
    // The row's actions: Enter on its actions cell opens its menu; Revoke invite… asks.
    tab_to("Grid", "Invites", cx);
    cx.simulate_keystrokes("end");
    activate(cx, "enter");
    assert!(outline(cx).contains("Copy link"), "{}", outline(cx));
    activate(cx, "down");
    activate(cx, "enter");
    assert!(
        outline(cx).contains("Revoke invite ABCD-EFGH-JKMN?"),
        "{}",
        outline(cx)
    );
    let before = server.all_sent(fetch).len();
    press("Revoke invite", cx);
    let revoke: Pick = |c| matches!(c, Command::Directory(DirectoryCommand::RevokeInvite { .. }));
    assert!(server.sent(revoke).is_some());
    assert!(
        outline(cx).contains("Revoke invite ABCD-EFGH-JKMN?"),
        "waits"
    );
    let revoked = Invite {
        revoked: true,
        ..invite
    };
    answer(
        &server,
        &session,
        revoke,
        Reply::Directory(DirectoryReply::Invite(revoked)),
        cx,
    );
    assert!(
        !outline(cx).contains("Revoke invite ABCD-EFGH-JKMN?"),
        "{}",
        outline(cx)
    );
    assert_eq!(server.all_sent(fetch).len(), before + 1, "the list again");
}

#[gpui::test]
fn a_failed_join_says_why_with_try_again(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Discover, cx));
    cx.run_until_parked();
    let listing = DiscoverListing {
        id: id("books"),
        name: "Book Club".into(),
        description: String::new(),
        icon_colour: None,
        member_count: 12,
        created_at_ms: 1,
        joined: false,
        category: WorkspaceCategory::ALL[0],
        language: "en".into(),
    };
    let discover: Pick = |c| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::DiscoverWorkspaces(_))
        )
    };
    let found = DirectoryReply::Discovered {
        listings: vec![listing.clone()],
        total: 1,
    };
    answer(&server, &session, discover, Reply::Directory(found), cx);
    tab_until("ListItem", |l| l.starts_with("Book Club"), cx);
    activate(cx, "enter");
    let preview: Pick = |c| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::PreviewWorkspace { .. })
        )
    };
    let shown = WorkspacePreview {
        listing,
        channel_names: vec!["general".into()],
        rules_screening: false,
    };
    answer(
        &server,
        &session,
        preview,
        Reply::Directory(DirectoryReply::Preview(shown)),
        cx,
    );
    press("Join", cx);
    let join: Pick = |c| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::JoinWorkspace { .. })
        )
    };
    refuse(&server, &session, join, "This community is full.", cx);
    assert!(
        outline(cx).contains("This community is full."),
        "{}",
        outline(cx)
    );
    let before = server.all_sent(join).len();
    press("Try again", cx);
    assert_eq!(server.all_sent(join).len(), before + 1);
}

fn automod(words: &[&str]) -> AutomodRules {
    AutomodRules {
        workspace: id("acme"),
        block_links_from_new_members: false,
        new_member_minutes: 10,
        word_filter_enabled: true,
        words: words.iter().map(|w| (*w).to_owned()).collect(),
    }
}

#[gpui::test]
fn a_failed_automod_save_keeps_the_edits(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Moderation, cx);
    let fetch: Pick = |c| matches!(c, Command::Access(AccessCommand::FetchAutomodRules { .. }));
    answer(
        &server,
        &session,
        fetch,
        Reply::Access(AccessReply::Automod(automod(&["spam"]))),
        cx,
    );
    assert!(outline(cx).contains("spam"), "{}", outline(cx));
    tab_to("MultilineTextInput", "Listed words, one per line", cx);
    cx.simulate_input("scam ");
    cx.run_until_parked();
    // Someone else's change comes while the person edits: their words stay.
    server.say(Event::Pushed(Push::Access(AccessPush::AutomodUpdated(
        automod(&["eggs"]),
    ))));
    poke(&session, cx);
    assert!(outline(cx).contains("scam"), "{}", outline(cx));
    press("Save automod", cx);
    let save: Pick = |c| matches!(c, Command::Access(AccessCommand::UpdateAutomod(_)));
    refuse(&server, &session, save, "Automod didn't save.", cx);
    let shown = outline(cx);
    assert!(
        shown.contains("Automod didn't save.") && shown.contains("scam"),
        "{shown}"
    );
}

fn held(name: &str) -> HeldMessage {
    HeldMessage {
        id: id(name),
        workspace: id("acme"),
        channel: id("general"),
        author: id(name),
        text: Some(format!("{name} says hi")),
        reply_to: None,
        matched: "hi".into(),
        status: HeldStatus::Pending,
        held_at_ms: 1,
        decided_by: None,
        decided_at_ms: None,
        reason: String::new(),
        message: None,
    }
}

#[gpui::test]
fn approve_and_reject_wait_for_their_answer(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Moderation, cx);
    let fetch: Pick = |c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHeldMessages(_))
        )
    };
    let page = HeldPage {
        held: vec![held("h1"), held("h2")],
        more: false,
        total: 2,
    };
    answer(
        &server,
        &session,
        fetch,
        Reply::Messaging(MessagingReply::HeldPage(page)),
        cx,
    );
    let buttons = |cx: &mut VisualTestContext, word: &str| -> Vec<(String, bool)> {
        let tree = snapshot(cx);
        tree.root
            .walk()
            .into_iter()
            .map(|(_, n)| n)
            .filter(|n| {
                n.role == "Button" && n.label.as_deref().is_some_and(|l| l.starts_with(word))
            })
            .map(|n| (n.label.clone().unwrap(), n.focusable))
            .collect()
    };
    let approve = buttons(cx, "Approve ");
    assert_eq!(approve.len(), 2, "{approve:?}");
    let review: Pick = |c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::ReviewHeldMessage { .. })
        )
    };
    // Approve asks first too, with an optional reason (the server records it for both).
    press(&approve[0].0, cx);
    assert!(
        outline(cx).contains("Approve the message from"),
        "{}",
        outline(cx)
    );
    assert!(server.sent(review).is_none(), "not yet");
    tab_to("TextInput", "Reason (optional)", cx);
    cx.simulate_input("fine");
    press("Approve", cx);
    let sent = server.command(server.sent(review).unwrap()).unwrap();
    let Command::Messaging(MessagingCommand::ReviewHeldMessage {
        approve: true,
        reason,
        ..
    }) = sent
    else {
        panic!("{sent:?}")
    };
    assert_eq!(reason, "fine");
    // On its way: the dialog waits (another press does nothing) and the line's buttons
    // wait; the other line's don't.
    activate(cx, "enter");
    assert_eq!(server.all_sent(review).len(), 1);
    assert!(!buttons(cx, "Reject ")[0].1);
    assert!(buttons(cx, "Reject ")[1].1);
    let mut decided = held("h1");
    decided.status = HeldStatus::Approved;
    answer(
        &server,
        &session,
        review,
        Reply::Messaging(MessagingReply::Held(Box::new(decided))),
        cx,
    );
    // The line is gone: it is said, and focus is on the next line, not on its Approve, so
    // another Enter does nothing.
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert!(
        said.as_deref()
            .is_some_and(|t| t.starts_with("The message from") && t.ends_with("was approved.")),
        "{said:?}"
    );
    let tree = snapshot(cx);
    let next = tree
        .root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.role == "Group" && n.focused)
        .unwrap_or_else(|| panic!("{:?}\n{}", tree.focused, tree.root.outline()));
    assert!(
        next.label
            .as_deref()
            .is_some_and(|l| l.contains("h2 says hi")),
        "{:?}\n{}",
        next.label,
        tree.root.outline()
    );
    activate(cx, "enter");
    assert_eq!(server.all_sent(review).len(), 1);
    let reject = buttons(cx, "Reject ");
    assert_eq!(reject.len(), 1, "{reject:?}");
    let other = reject[0].0.clone();
    // Reject asks first, with an optional reason.
    press(&other, cx);
    assert!(
        outline(cx).contains("Reject the message from"),
        "{}",
        outline(cx)
    );
    assert_eq!(server.all_sent(review).len(), 1, "not yet");
    tab_to("TextInput", "Reason (optional)", cx);
    cx.simulate_input("off topic");
    press("Reject", cx);
    let sent = server.command(server.sent(review).unwrap()).unwrap();
    let Command::Messaging(MessagingCommand::ReviewHeldMessage {
        approve: false,
        reason,
        ..
    }) = sent
    else {
        panic!("{sent:?}")
    };
    assert_eq!(reason, "off topic");
}
