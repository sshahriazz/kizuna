//! Settings' account pages, live (S17), headless: Sessions and devices loads (the skeleton),
//! lists where you're signed in with this device first, matching its snapshot, and Revoke asks
//! first then signs that session out; Security activity lists what happened, where, and "This
//! wasn't me" says what to do; Privacy asks for an export, refuses to delete an account that
//! owns shared workspaces (naming them, and what to do first), and otherwise deletes only once
//! "delete my account" is typed.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::audit::{AuditPage, SecurityKind};
use kizuna_client_core::backend::compliance::{DataRequestKind, DataRequestStatus};
use kizuna_client_core::backend::{
    AuditCommand, AuditReply, ComplianceCommand, ComplianceReply, DataRequest,
};
use kizuna_client_view::settings::words;
use kizuna_feature_settings::Page;
use kizuna_session::{
    Command, Event, IdentityCommand, IdentityReply, Platform, Push, Reply, RevokeTarget,
};
use settings_support::{
    DAY, HOUR, answer, entry, fetch_requests, fetch_sessions, focused, labelled, me, open_at,
    page_outline, press, session, tab_to,
};
use support::world::{id, shell_window, workspace};
use support::{NOW_MS, baseline, find, snapshot};

#[gpui::test]
fn sessions_list_where_you_are_signed_in_and_revoke_asks_first(cx: &mut TestAppContext) {
    let (view, server, session_entity, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Sessions, cx);
    assert!(labelled(&snapshot(cx), |l| l == words::SESSIONS_LOADING));
    let list = vec![
        session("MacBook Pro", Platform::Macos, 0, true),
        session("iPhone", Platform::Ios, 2 * HOUR, false),
        session("Framework", Platform::Linux, 3 * DAY, false),
    ];
    let reply = Reply::Identity(IdentityReply::Sessions(list));
    answer(&server, &session_entity, fetch_sessions, reply, cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for name in ["Revoke iPhone", "Revoke Framework", words::SIGN_OUT_OTHERS] {
        assert!(
            find(&tree, "Button", |l| l == name).is_some(),
            "{name:?}:\n{outline}"
        );
    }
    assert!(
        find(&tree, "Button", |l| l == "Revoke MacBook Pro").is_none(),
        "this device isn't revoked here:\n{outline}"
    );
    assert!(labelled(&tree, |l| l == words::SESSION_LIMITS), "{outline}");
    baseline::check("settings-sessions", &page_outline(words::SESSIONS, cx));

    // Revoke asks first; Cancel is where focus starts.
    press("Revoke iPhone", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "AlertDialog", |l| l == words::REVOKE_TITLE).is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(
        server
            .sent(|c| matches!(c, Command::Identity(IdentityCommand::RevokeSessions(_))))
            .is_none()
    );
    assert_eq!(focused(cx).as_deref(), Some("dialog:revoke-cancel"));
    press(words::REVOKE_CONFIRM, cx);
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::RevokeSessions(_))))
        .expect("the revoke went");
    assert_eq!(
        server.command(sent),
        Some(Command::Identity(IdentityCommand::RevokeSessions(
            RevokeTarget::One(id("iPhone"))
        )))
    );
}

#[gpui::test]
fn security_activity_says_what_happened_and_what_to_do_if_it_wasnt_you(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Security, cx);
    let page = AuditPage {
        entries: vec![
            entry("in", HOUR, "auth.signed_in", SecurityKind::SignIn, 1),
            entry(
                "failed",
                13 * HOUR,
                "auth.sign_in_failed",
                SecurityKind::FailedSignIn,
                3,
            ),
        ],
        more: false,
        total: 2,
    };
    let fetch = |c: &Command| matches!(c, Command::Audit(AuditCommand::FetchAuditEvents(_)));
    answer(
        &server,
        &session,
        fetch,
        Reply::Audit(AuditReply::Events(page)),
        cx,
    );

    let tree = snapshot(cx);
    assert!(
        find(&tree, "ListItem", |l| l.starts_with("3 failed sign-ins")).is_some(),
        "{}",
        tree.root.outline()
    );
    baseline::check("settings-security", &page_outline(words::SECURITY, cx));

    let not_me = find(&tree, "Button", |l| l.starts_with(words::NOT_ME))
        .and_then(|n| n.label.clone())
        .expect("This wasn't me");
    press(&not_me, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "AlertDialog", |l| l == words::NOT_ME_TITLE).is_some(),
        "{outline}"
    );
    assert!(labelled(&tree, |l| l == words::NOT_ME_STEP_2), "{outline}");
    press(words::GOT_IT, cx);
    assert!(find(&snapshot(cx), "AlertDialog", |_| true).is_none());
}

#[gpui::test]
fn deleting_waits_for_shared_workspaces_you_own(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let mut studio = workspace("studio");
    studio.name = "Studio".into();
    studio.owner_id = me();
    studio.member_count = 4;
    server.say(Event::Pushed(Push::WorkspaceCreated(studio)));
    support::poke(&session, cx);
    open_at(&view, Page::Privacy, cx);
    let reply = Reply::Compliance(ComplianceReply::Requests(Vec::new()));
    answer(&server, &session, fetch_requests, reply, cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l.contains("Studio")
            && l.ends_with(words::OWNER_FIRST_ADVICE)),
        "the page names them, and what to do first:\n{outline}"
    );
    let delete = find(&tree, "Button", |l| l == words::DELETE_BUTTON).expect("the button");
    assert!(!delete.clickable, "{outline}");
    baseline::check("settings-privacy-owner", &page_outline(words::PRIVACY, cx));
}

#[gpui::test]
fn an_export_is_asked_for_and_deleting_needs_the_words_typed(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Privacy, cx);
    let reply = Reply::Compliance(ComplianceReply::Requests(Vec::new()));
    answer(&server, &session, fetch_requests, reply, cx);
    baseline::check("settings-privacy", &page_outline(words::PRIVACY, cx));

    press(words::EXPORT, cx);
    assert!(
        server
            .sent(|c| matches!(c, Command::Compliance(ComplianceCommand::RequestDataExport)))
            .is_some()
    );

    // Delete: the dialog, focus in its field; typed wrong, the field says so.
    press(words::DELETE_BUTTON, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "AlertDialog", |l| l == words::DELETE_TITLE).is_some(),
        "{}",
        tree.root.outline()
    );
    let erase = |c: &Command| {
        matches!(
            c,
            Command::Compliance(ComplianceCommand::RequestAccountErasure { .. })
        )
    };
    cx.simulate_input("delete it");
    press(words::DELETE, cx);
    assert!(server.sent(erase).is_none());
    assert!(find(&snapshot(cx), "AlertDialog", |_| true).is_some());

    // Typed right: it goes, and the dialog closes once the server has scheduled it.
    tab_to("TextInput", words::DELETE_FIELD, cx);
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("delete my account");
    press(words::DELETE, cx);
    let asked = server.sent(erase).expect("the deletion went");
    let scheduled = DataRequest {
        id: id("erase"),
        kind: DataRequestKind::Erasure,
        status: DataRequestStatus::Scheduled,
        requested_at_ms: NOW_MS,
        due_at_ms: NOW_MS + 30 * DAY,
        grace_ends_at_ms: Some(NOW_MS + 30 * DAY),
        completed_at_ms: None,
        download_expires_at_ms: None,
        size_bytes: 0,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Compliance(ComplianceReply::Request(scheduled))),
    ));
    support::poke(&session, cx);
    let tree = snapshot(cx);
    assert!(find(&tree, "AlertDialog", |_| true).is_none());
    assert!(
        find(&tree, "Button", |l| l == words::UNDO).is_some(),
        "{}",
        tree.root.outline()
    );
}
