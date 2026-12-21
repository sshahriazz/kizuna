//! Settings' second paths, live (S17), headless: signing out of the other sessions keeps this
//! device; Undo takes back a scheduled deletion; older security activity that fails to load
//! says so with Retry, which asks again; an appearance change the server refused offers Retry,
//! which sends it again; "This wasn't me" says which entry first. Notifications' email digest
//! (G77) is chosen from its select, synced, and said.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::audit::{AuditPage, SecurityKind};
use kizuna_client_core::backend::compliance::{DataRequestKind, DataRequestStatus};
use kizuna_client_core::backend::{
    AuditCommand, AuditReply, ComplianceCommand, ComplianceReply, DataRequest, EmailDigest,
    ReadStateCommand,
};
use kizuna_client_view::settings::words;
use kizuna_feature_settings::Page;
use kizuna_feature_settings::appearance::{self, Change};
use kizuna_session::{
    ApiError, BackendError, Command, ErrorCode, Event, IdentityCommand, IdentityReply, Platform,
    Reply, RevokeTarget,
};
use kizuna_ui_kit::theme::Mode;
use settings_support::{
    DAY, HOUR, answer, entry, fetch_requests, fetch_sessions, labelled, open_at, press, session,
    tab_to,
};
use support::world::{id, shell_window};
use support::{NOW_MS, activate, find, poke, snapshot};

/// A failure the engine doesn't try again by itself, and Retry can help with.
fn unavailable() -> BackendError {
    BackendError::Api(ApiError::new(
        ErrorCode::Unspecified,
        "Something went wrong.",
    ))
}

#[gpui::test]
fn signing_out_of_the_other_sessions_keeps_this_device(cx: &mut TestAppContext) {
    let (view, server, session_entity, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Sessions, cx);
    let list = vec![
        session("MacBook Pro", Platform::Macos, 0, true),
        session("iPhone", Platform::Ios, 2 * HOUR, false),
        session("Framework", Platform::Linux, 3 * DAY, false),
    ];
    let reply = Reply::Identity(IdentityReply::Sessions(list));
    answer(&server, &session_entity, fetch_sessions, reply, cx);

    press(words::SIGN_OUT_OTHERS, cx);
    assert!(
        find(&snapshot(cx), "AlertDialog", |l| l
            == words::SIGN_OUT_OTHERS_TITLE)
        .is_some()
    );
    press(words::SIGN_OUT_OTHERS_CONFIRM, cx);
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::RevokeSessions(_))))
        .and_then(|id| server.command(id));
    assert_eq!(
        sent,
        Some(Command::Identity(IdentityCommand::RevokeSessions(
            RevokeTarget::AllOthers
        )))
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "ListItem", |l| l.starts_with("MacBook Pro")).is_some(),
        "this device stays:\n{outline}"
    );
    for gone in ["iPhone", "Framework"] {
        assert!(
            find(&tree, "ListItem", |l| l.starts_with(gone)).is_none(),
            "{gone} is signed out:\n{outline}"
        );
    }
}

#[gpui::test]
fn undo_takes_back_a_scheduled_deletion(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Privacy, cx);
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
    let reply = Reply::Compliance(ComplianceReply::Requests(vec![scheduled]));
    answer(&server, &session, fetch_requests, reply, cx);
    press(words::UNDO, cx);
    assert!(
        server
            .sent(|c| matches!(
                c,
                Command::Compliance(ComplianceCommand::CancelAccountErasure)
            ))
            .is_some()
    );
}

#[gpui::test]
fn older_activity_that_fails_offers_retry_and_this_wasnt_me_names_the_entry(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Security, cx);
    let page = AuditPage {
        entries: vec![entry("in", HOUR, "auth.signed_in", SecurityKind::SignIn, 1)],
        more: true,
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

    // "This wasn't me": the entry, then what to do.
    let tree = snapshot(cx);
    let not_me = find(&tree, "Button", |l| l.starts_with(words::NOT_ME))
        .and_then(|n| n.label.clone())
        .unwrap();
    press(&not_me, cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("Signed in")
            && l.contains("MacBook Pro")),
        "{}",
        tree.root.outline()
    );
    press(words::GOT_IT, cx);

    press(words::SHOW_MORE, cx);
    let asked = server.all_sent(fetch);
    assert_eq!(asked.len(), 2, "older activity asked for");
    server.say(Event::Reply(*asked.last().unwrap(), Err(unavailable())));
    poke(&session, cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == words::ACTIVITY_MORE_FAILED),
        "{}",
        tree.root.outline()
    );
    let retry = find(&tree, "Button", |l| l == "Try again")
        .and_then(|n| n.label.clone())
        .unwrap_or_else(|| panic!("Retry:\n{}", tree.root.outline()));
    press(&retry, cx);
    assert_eq!(server.all_sent(fetch).len(), 3, "Retry asked again");
}

#[gpui::test]
fn a_refused_appearance_change_offers_retry(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Appearance, cx);
    cx.update(|_, cx| appearance::change(Change::Mode(Mode::Dark), cx));
    let update =
        |c: &Command| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_)));
    let sent = server.sent(update).expect("the change went");
    server.say(Event::Reply(sent, Err(unavailable())));
    poke(&session, cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.starts_with(words::NOT_SYNCED)),
        "{}",
        tree.root.outline()
    );
    let retry = find(&tree, "Button", |l| l == "Try again")
        .and_then(|n| n.label.clone())
        .unwrap_or_else(|| panic!("Retry:\n{}", tree.root.outline()));
    press(&retry, cx);
    assert_eq!(server.all_sent(update).len(), 2, "Retry sent it again");
}

#[gpui::test]
fn the_email_digest_is_chosen_synced_and_said(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Notifications, cx);
    tab_to("ComboBox", "Email digest: Never", cx);
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    activate(cx, "enter");
    let sent = server
        .sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::SetNotificationPrefs(_))
            )
        })
        .and_then(|id| server.command(id));
    let Some(Command::ReadState(ReadStateCommand::SetNotificationPrefs(prefs))) = sent else {
        panic!("the digest went to the server: {sent:?}");
    };
    assert_eq!(prefs.digest, Some(EmailDigest::Weekly));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Status", |l| l == "Email digest: Weekly.").is_some(),
        "{}",
        tree.root.outline()
    );
}
