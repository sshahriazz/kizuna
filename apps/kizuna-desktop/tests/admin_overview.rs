//! Overview's details and owner, and the audit log's export, headless (batch 5b). Save is
//! disabled until something changes; an empty name is said under the field and nothing goes;
//! once the server has the change, "Changes saved." shows. Transfer ownership offers only the
//! members who can manage the workspace, waits until one is chosen, names them, and says who
//! owns it once done. Export asks for the log in its own pages (the largest, never the list
//! shown), writing each to the file chosen as it comes.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::audit::{AuditEntry, AuditPage};
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, AuditCommand, AuditReply, EffectivePermissions, Roles, Subject,
    WorkspaceGrant,
};
use kizuna_feature_admin::Page;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Reply, Session};
use support::admin::{
    Pick, answer, fetch_members, fetch_roles, member, outline, press, role, settings, tab_to,
    usable,
};
use support::world::{id, shell_window, workspace};
use support::{TestServer, activate, poke, snapshot};

fn fetch_permissions(c: &Command) -> bool {
    matches!(
        c,
        Command::Access(AccessCommand::FetchEffectivePermissions { .. })
    )
}

fn update(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::UpdateWorkspace(_)))
}

fn transfer(c: &Command) -> bool {
    matches!(
        c,
        Command::Directory(DirectoryCommand::TransferOwnership { .. })
    )
}

/// The person owns "acme" (`owner`), or may manage it without owning it.
fn permissions(owner: bool) -> Reply {
    Reply::Access(AccessReply::Permissions(EffectivePermissions {
        workspace: id("acme"),
        owner,
        my_position: if owner { i32::MAX } else { 2 },
        capabilities: vec!["manage_workspace".into(), "view_audit_log".into()],
        denied: Vec::new(),
        channels: Vec::new(),
    }))
}

/// Overview, open, its roles known: Admin may manage the workspace.
fn overview(
    owner: bool,
    cx: &mut TestAppContext,
) -> (TestServer, Entity<Session>, &mut VisualTestContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::Overview, cx);
    if server.sent(fetch_permissions).is_some() {
        answer(&server, &session, fetch_permissions, permissions(owner), cx);
    }
    let roles = Reply::Access(AccessReply::Roles(Roles {
        workspace: id("acme"),
        roles: vec![role("Admin", 2), role("Member", 0)],
        grants: vec![WorkspaceGrant {
            workspace: id("acme"),
            capability: "manage_workspace".into(),
            to: Subject::Role(id("Admin")),
            until_ms: None,
        }],
        my_position: 2,
    }));
    answer(&server, &session, fetch_roles, roles, cx);
    (server, session, cx)
}

#[gpui::test]
fn save_waits_for_a_change_says_an_empty_name_and_then_that_it_saved(cx: &mut TestAppContext) {
    let (server, session, cx) = overview(true, cx);
    assert!(!usable("Button", "Save", cx), "nothing to save yet");
    tab_to("TextInput", "Name", cx);
    cx.simulate_keystrokes("cmd-a backspace");
    poke(&session, cx);
    press("Save", cx);
    let shown = outline(cx);
    assert!(shown.contains("Give the workspace a name."), "{shown}");
    assert!(server.sent(update).is_none(), "nothing went");
    tab_to("TextInput", "Name", cx);
    cx.simulate_input("Acme HQ");
    poke(&session, cx);
    assert!(
        !outline(cx).contains("Give the workspace a name."),
        "fixed as typed"
    );
    press("Save", cx);
    let Some(Command::Directory(DirectoryCommand::UpdateWorkspace(change))) =
        server.command(server.sent(update).expect("the change went"))
    else {
        unreachable!()
    };
    assert_eq!(change.name.as_deref(), Some("Acme HQ"));
    assert_eq!(change.description, None, "only what changed");
    let mut now = workspace("acme");
    now.name = "Acme HQ".into();
    answer(
        &server,
        &session,
        update,
        Reply::Directory(DirectoryReply::WorkspaceUpdated(now)),
        cx,
    );
    let shown = outline(cx);
    assert!(shown.contains("Changes saved."), "{shown}");
    assert!(!usable("Button", "Save", cx), "nothing left to save");
}

#[gpui::test]
fn ownership_goes_only_to_someone_who_can_manage_the_workspace(cx: &mut TestAppContext) {
    let (server, session, cx) = overview(true, cx);
    press("Transfer ownership", cx);
    let mut ada = member("ada");
    ada.roles = vec![id("Admin")];
    let found = Reply::Directory(DirectoryReply::Members(
        kizuna_client_core::backend::MemberPage {
            members: vec![member("cy"), ada],
            total: 2,
            groups: Vec::new(),
        },
    ));
    answer(&server, &session, fetch_members, found, cx);
    let shown = outline(cx);
    assert!(!shown.contains("@cy"), "cy can't manage it:\n{shown}");
    assert!(
        !shown.contains("Make @ada the owner?"),
        "no one is picked for them:\n{shown}"
    );
    // The dialog's own button (the page's stays behind it), disabled until someone is chosen.
    let waits = |cx: &mut VisualTestContext| {
        snapshot(cx).root.walk().into_iter().any(|(_, n)| {
            n.role == "Button" && n.label.as_deref() == Some("Transfer ownership") && !n.focusable
        })
    };
    assert!(waits(cx), "it waits for someone to be chosen:\n{shown}");
    tab_to("ComboBox", "Who", cx);
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    let shown = outline(cx);
    assert!(shown.contains("@ada"), "{shown}");
    activate(cx, "enter");
    let shown = outline(cx);
    assert!(shown.contains("Make @ada the owner?"), "named:\n{shown}");
    assert!(!waits(cx), "chosen, it may go:\n{shown}");
    press("Transfer ownership", cx);
    let Some(Command::Directory(DirectoryCommand::TransferOwnership { to, .. })) =
        server.command(server.sent(transfer).expect("the transfer went"))
    else {
        unreachable!()
    };
    assert_eq!(to, id("ada"));
    let mut now = workspace("acme");
    now.owner_id = id("ada");
    answer(
        &server,
        &session,
        transfer,
        Reply::Directory(DirectoryReply::WorkspaceUpdated(now)),
        cx,
    );
    let shown = outline(cx);
    assert!(shown.contains("ada owns the workspace now."), "{shown}");
}

#[gpui::test]
fn only_the_owner_may_hand_the_workspace_on(cx: &mut TestAppContext) {
    let (_server, _session, cx) = overview(false, cx);
    assert!(!usable("Button", "Transfer ownership", cx));
    assert!(
        usable("Button", "Upload picture", cx),
        "managers change the icon"
    );
}

#[gpui::test]
fn export_fetches_the_whole_log_and_writes_every_entry(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    settings(&view, Page::AuditLog, cx);
    if server.sent(fetch_permissions).is_some() {
        answer(&server, &session, fetch_permissions, permissions(true), cx);
    }
    let fetch: Pick = |c| matches!(c, Command::Audit(AuditCommand::FetchAuditEvents(_)));
    let page = |name: &str, more: bool| {
        Reply::Audit(AuditReply::Events(AuditPage {
            entries: vec![AuditEntry::new(id(name), 60_000, "role.updated")],
            more,
            total: 2,
        }))
    };
    answer(&server, &session, fetch, page("shown", true), cx);
    let asked = server.all_sent(fetch).len();
    press("Export", cx);
    let folder = std::env::temp_dir().join(format!("kizuna-export-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("acme.csv");
    let into = file.clone();
    cx.simulate_new_path_selection(move |_| Some(into));
    poke(&session, cx);
    assert_eq!(
        server.all_sent(fetch).len(),
        asked + 1,
        "its own first page"
    );
    let limit = |server: &TestServer| match server.command(server.sent(fetch).unwrap()) {
        Some(Command::Audit(AuditCommand::FetchAuditEvents(q))) => (q.limit, q.before.is_some()),
        _ => unreachable!(),
    };
    assert_eq!(
        limit(&server),
        (100, false),
        "the largest page, from the top"
    );
    assert!(outline(cx).contains("Exporting…"), "{}", outline(cx));
    answer(&server, &session, fetch, page("e1", true), cx);
    assert_eq!(server.all_sent(fetch).len(), asked + 2, "the next page");
    assert_eq!(limit(&server), (100, true), "after the last one written");
    answer(&server, &session, fetch, page("e2", false), cx);
    cx.run_until_parked();
    let shown = outline(cx);
    assert!(shown.contains("Exported 2 entries."), "{shown}");
    let csv = std::fs::read_to_string(&file).unwrap();
    assert_eq!(
        csv.lines().count(),
        3,
        "the header and both entries:\n{csv}"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}
