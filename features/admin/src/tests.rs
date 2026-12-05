//! Workspace settings, by keyboard.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Entity, Focusable, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use kizuna_client_core::mock;
use kizuna_session::{
    Backend, BackendError, Command, CommandId, Event, MockBackend, Reply, SessionEvent, Status,
    Workspace, WorkspaceKind,
};
use kizuna_ui_kit::focus;

use super::*;
use crate::invites::expires_in;
use crate::model::{CAPABILITIES, Level, Standing, timeout_until};

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map_or_else(|| "nothing".into(), |n| n.to_string())
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

/// Tab (the shell's root moves focus; the page stands alone here).
fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

/// Tabs until `name` has focus.
fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..60 {
        if focused(cx) == name {
            return;
        }
        tab(cx);
    }
    panic!("never reached {name}; at {}", focused(cx));
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn open(cx: &mut TestAppContext) -> (Entity<WorkspaceSettings>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        kizuna_ui_kit::shortcuts::register(cx, shortcuts());
        kizuna_ui_kit::shortcuts::apply(cx);
    });
    let (view, cx) = cx.add_window_view(WorkspaceSettings::new);
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

/// Shows `id` and moves into its page (Enter on the navigation).
fn show(view: &Entity<WorkspaceSettings>, id: &str, cx: &mut VisualTestContext) {
    let shown = view.update_in(cx, |v, w, cx| v.select(id, w, cx));
    assert!(shown, "{id}");
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    press(cx, "enter");
}

fn events(
    view: &Entity<WorkspaceSettings>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<AdminEvent>>>, gpui::Subscription) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let sub = cx
        .update(|_, cx| cx.subscribe(view, move |_, e: &AdminEvent, _| log.borrow_mut().push(*e)));
    (seen, sub)
}

fn admin<R>(
    view: &Entity<WorkspaceSettings>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&Admin) -> R,
) -> R {
    cx.update(|_, cx| f(view.read(cx).admin().read(cx)))
}

#[test]
fn the_inventory_is_well_formed() {
    for s in SCREENS {
        assert!(s.id.starts_with("admin."), "{}", s.id);
        assert_eq!(s.area, "Settings: workspace");
        assert_eq!(s.place, Place::Page);
        assert!(s.path.starts_with("Workspace menu → Workspace settings → "));
        assert!(!s.covers.is_empty());
    }
    let mut ids: Vec<_> = SCREENS.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), SCREENS.len());
    assert_eq!(shortcuts().len(), 6);
}

#[gpui::test]
fn every_page_can_be_selected(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert_eq!(view.read_with(cx, |v, _| v.current()), "admin.overview");
    for s in SCREENS {
        let shown = view.update_in(cx, |v, w, cx| v.select(s.id, w, cx));
        cx.run_until_parked();
        assert!(shown, "{}", s.id);
        assert_eq!(view.read_with(cx, |v, _| v.current()), s.id);
        let selector: &'static str = Box::leak(format!("{}:populated", s.id).into_boxed_str());
        assert!(cx.debug_bounds(selector).is_some(), "{} drawn", s.id);
    }
    let unknown = view.update_in(cx, |v, w, cx| v.select("admin.nope", w, cx));
    assert!(!unknown);
    assert_eq!(view.read_with(cx, |v, _| v.current()), "admin.agents");
}

#[gpui::test]
fn the_navigation_moves_closes_and_enters(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (seen, _sub) = events(&view, cx);
    assert_eq!(focused(cx), "list:Workspace settings");
    key(cx, "down");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "admin.roles");
    assert!(cx.debug_bounds("admin.roles:populated").is_some());
    key(cx, "end");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "admin.agents");
    key(cx, "home");
    assert_eq!(view.read_with(cx, |v, _| v.current()), "admin.overview");

    // Enter: into the page.
    press(cx, "enter");
    assert_eq!(focused(cx), "field:Workspace name");

    // The close button, then Esc.
    let nav = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&nav, cx));
    back(cx);
    assert_eq!(focused(cx), "button:Close settings");
    press(cx, "enter");
    assert_eq!(*seen.borrow(), [AdminEvent::Close]);
    key(cx, "escape");
    assert_eq!(*seen.borrow(), [AdminEvent::Close, AdminEvent::Close]);
}

#[gpui::test]
fn the_overview_saves_its_changes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.overview", cx);
    assert_eq!(focused(cx), "field:Workspace name");
    key(cx, "end");
    type_in(cx, " HQ");
    tab_to(cx, "button:Default channel: #general");
    press(cx, "enter");
    key(cx, "home");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Default channel: #announcements");
    tab(cx);
    assert_eq!(focused(cx), "button:Save");
    press(cx, "enter");
    assert!(cx.debug_bounds("overview-saved").is_some());
    assert_eq!(admin(&view, cx, |a| a.name.to_string()), "Kizuna HQ");
    let top = admin(&view, cx, |a| a.log[0].clone());
    assert_eq!(top.action.as_ref(), "Updated workspace");
    assert_eq!(top.changes.len(), 2, "name and default channel");

    // The owner is a person: hand the workspace to another admin (asks
    // first).
    assert_eq!(admin(&view, cx, |a| a.owner), "ada");
    tab_to(cx, "button:Transfer ownership: Transfer ownership");
    press(cx, "enter");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    press(cx, "enter");
    assert_eq!(admin(&view, cx, |a| a.owner), "mei");
    let top = admin(&view, cx, |a| a.log[0].clone());
    assert_eq!(top.action.as_ref(), "Transferred ownership");
}

#[gpui::test]
fn roles_reorder_edit_and_toggle_permissions(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.roles", cx);
    let roles = view.read_with(cx, |v, _| v.roles().clone());
    assert_eq!(focused(cx), "list:Roles");
    assert_eq!(roles.read_with(cx, |r, _| r.active()), 0, "Admin");

    // ↓ chooses Moderator; ⌥⇧↑ moves it above Admin, and no further.
    key(cx, "down");
    assert_eq!(roles.read_with(cx, |r, _| r.active()), 1);
    key(cx, "alt-shift-up");
    let order = |cx: &mut VisualTestContext| {
        roles.read_with(cx, |r, cx| {
            r.order(cx)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(order(cx)[..2], ["Moderator", "Admin"]);
    assert_eq!(roles.read_with(cx, |r, _| r.active()), 0);
    key(cx, "alt-shift-up");
    assert_eq!(order(cx)[..2], ["Moderator", "Admin"], "already on top");
    key(cx, "alt-shift-down");
    assert_eq!(order(cx)[..2], ["Admin", "Moderator"]);
    assert!(
        !order(cx).iter().any(|r| r == "Owner"),
        "the owner is a person"
    );

    // The editor: name, colour (← →), mention switch.
    key(cx, "end");
    key(cx, "up");
    key(cx, "up");
    assert_eq!(order(cx)[2], "Release manager");
    assert_eq!(roles.read_with(cx, |r, _| r.active()), 2);
    tab(cx);
    assert_eq!(focused(cx), "field:Role name");
    key(cx, "end");
    type_in(cx, "s");
    assert_eq!(order(cx)[2], "Release managers");
    tab(cx);
    assert_eq!(focused(cx), "option:Teal");
    key(cx, "right");
    assert_eq!(focused(cx), "option:Blue");
    assert_eq!(
        admin(&view, cx, |a| a.roles[2].colour),
        crate::model::Swatch::Blue
    );
    tab(cx);
    assert_eq!(focused(cx), "switch:Anyone can mention this role");
    press(cx, "space");
    assert!(!admin(&view, cx, |a| a.roles[2].mentionable));

    // The matrix: one tab stop, arrows, Space.
    tab(cx);
    assert_eq!(focused(cx), "button:Delete role");
    tab(cx);
    assert_eq!(focused(cx), "grid:Who can do what");
    assert_eq!(roles.read_with(cx, |r, _| r.cell()), (0, 0));
    key(cx, "right");
    key(cx, "down");
    key(cx, "down");
    assert_eq!(roles.read_with(cx, |r, _| r.cell()), (2, 1));
    assert_eq!(CAPABILITIES[2], "Manage channels");
    assert!(!admin(&view, cx, |a| a.roles[1].has(2)), "Moderator can't");
    press(cx, "space");
    assert!(admin(&view, cx, |a| a.roles[1].has(2)), "now it can");
    key(cx, "left");
    press(cx, "space");
    assert!(
        !admin(&view, cx, |a| a.roles[0].has(2)),
        "Admin is a role like any other"
    );
    key(cx, "left");
    assert_eq!(
        roles.read_with(cx, |r, _| r.cell()),
        (2, 0),
        "stops at the edge"
    );

    // Delete the custom role (asks first).
    back(cx);
    assert_eq!(focused(cx), "button:Delete role");
    press(cx, "enter");
    assert!(roles.read_with(cx, |r, _| r.dialog_open()));
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    press(cx, "enter");
    assert!(!roles.read_with(cx, |r, _| r.dialog_open()));
    assert_eq!(admin(&view, cx, |a| a.roles.len()), 4);
    assert!(!order(cx).iter().any(|r| r.starts_with("Release")));
}

#[gpui::test]
fn channels_are_shared_with_roles_and_people(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.channel-access", cx);
    assert_eq!(focused(cx), "button:Channel: #security");
    tab(cx);
    assert_eq!(focused(cx), "list:People and roles");
    let access = |view: &Entity<WorkspaceSettings>, cx: &mut VisualTestContext| {
        admin(view, cx, |a| a.access_of("security").to_vec())
    };
    let private = |view: &Entity<WorkspaceSettings>, cx: &mut VisualTestContext| {
        admin(view, cx, |a| a.is_private("security"))
    };
    assert_eq!(access(&view, cx).len(), 4);
    assert!(private(&view, cx), "Member isn't on its list");
    key(cx, "down");
    tab(cx);
    assert_eq!(
        focused(cx),
        "button:Add people or roles: Add people or roles"
    );
    tab(cx);
    assert_eq!(focused(cx), "button:Remove");
    tab(cx);
    // Moderator can post.
    assert_eq!(focused(cx), "option:Access: Can post");
    key(cx, "right");
    assert_eq!(focused(cx), "option:Access: Can manage");
    assert_eq!(access(&view, cx)[1].level, Level::Manage);
    key(cx, "right");
    assert_eq!(focused(cx), "option:Access: Can see", "wraps round");
    assert_eq!(access(&view, cx)[1].level, Level::See);
    tab(cx);
    assert_eq!(focused(cx), "option:For how long: For good");
    key(cx, "right");
    assert_eq!(focused(cx), "option:For how long: 1 day");
    assert_eq!(access(&view, cx)[1].until, Some(timeout_until(24 * 60)));
    assert_eq!(
        access(&view, cx)[1].describe(),
        format!("Can see until {}", timeout_until(24 * 60))
    );

    // Share it with everyone (the base role, first in the menu): public.
    tab_to(cx, "button:Add people or roles: Add people or roles");
    press(cx, "enter");
    press(cx, "enter");
    let names: Vec<_> = access(&view, cx)
        .iter()
        .map(|a| admin(&view, cx, |ad| ad.who_name(&a.who).to_string()))
        .collect();
    assert_eq!(
        names,
        [
            "Admin",
            "Moderator",
            "Release manager",
            "Elena Petrova",
            "Member"
        ]
    );
    assert_eq!(access(&view, cx)[4].level, Level::Post);
    assert!(!private(&view, cx));
    assert_eq!(focused(cx), "list:People and roles");

    // And take it off again (asks first): private.
    tab_to(cx, "button:Remove");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    press(cx, "enter");
    assert_eq!(access(&view, cx).len(), 4);
    assert!(private(&view, cx));

    // Mute someone for a day, then unmute them.
    tab_to(cx, "option:Mute for: 1 hour");
    key(cx, "right");
    assert_eq!(focused(cx), "option:Mute for: 1 day");
    tab_to(cx, "button:Mute someone: Mute someone");
    press(cx, "enter");
    press(cx, "enter");
    let mutes = admin(&view, cx, |a| a.mutes_of("security").to_vec());
    assert_eq!(mutes.len(), 1);
    assert_eq!(mutes[0].until, timeout_until(24 * 60));
    assert_eq!(focused(cx), "list:Muted");
    tab_to(cx, "button:Unmute");
    press(cx, "enter");
    assert!(admin(&view, cx, |a| a.mutes_of("security").is_empty()));
}

#[gpui::test]
fn members_get_roles_time_outs_and_bans(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.members", cx);
    let members = view.read_with(cx, |v, _| v.members().clone());
    assert_eq!(focused(cx), "field:Find a member");
    assert_eq!(members.read_with(cx, |m, cx| m.total(cx)), 1_284);
    type_in(cx, "mei.chen");
    assert_eq!(members.read_with(cx, |m, _| m.shown()), ["mei"]);
    key(cx, "down");
    assert_eq!(focused(cx), "list:Members");

    // Enter: the actions. Roles: a menu of checked roles.
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Roles: Roles");
    press(cx, "enter");
    assert!(members.read_with(cx, |m, _| m.menu_open()));
    key(cx, "down");
    press(cx, "enter");
    let mei = mock::person_by_id("mei");
    assert_eq!(
        admin(&view, cx, |a| a.roles_of(mei)),
        ["admin", "moderator"]
    );

    // Time out for an hour (asks first).
    tab(cx);
    assert_eq!(focused(cx), "button:Time out");
    press(cx, "enter");
    assert!(members.read_with(cx, |m, _| m.dialog_open()));
    assert_eq!(focused(cx), "button:Cancel");
    back(cx);
    assert_eq!(focused(cx), "field:Reason");
    back(cx);
    assert_eq!(focused(cx), "button:Duration: 1 hour");
    tab_to(cx, "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Time out");
    press(cx, "enter");
    assert_eq!(
        admin(&view, cx, |a| a.standing("mei")),
        Standing::TimedOut("12:20".into())
    );
    assert_eq!(
        members.read_with(cx, |m, cx| m.note("mei", cx)).as_deref(),
        Some("Timed out until 12:20")
    );

    // Ban, deleting a day of messages, with a reason.
    tab_to(cx, "button:Ban");
    press(cx, "enter");
    back(cx);
    assert_eq!(focused(cx), "field:Reason");
    type_in(cx, "Spam");
    back(cx);
    assert_eq!(focused(cx), "button:Delete their messages from: Last hour");
    press(cx, "enter");
    key(cx, "down");
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(
        focused(cx),
        "button:Delete their messages from: Last 24 hours"
    );
    tab_to(cx, "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Ban");
    press(cx, "enter");
    assert_eq!(admin(&view, cx, |a| a.standing("mei")), Standing::Banned);
    assert_eq!(
        members.read_with(cx, |m, cx| m.note("mei", cx)).as_deref(),
        Some("Banned")
    );
    let ban = admin(&view, cx, |a| a.bans[0].clone());
    assert_eq!(ban.who.as_ref(), "Mei Chen");
    assert_eq!(ban.reason.as_ref(), "Spam");
    let logged = admin(&view, cx, |a| a.log[0].changes.clone());
    assert_eq!(logged[1].2.as_ref(), "Last 24 hours");
}

#[gpui::test]
fn kicked_members_leave_the_list(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.members", cx);
    let members = view.read_with(cx, |v, _| v.members().clone());
    type_in(cx, "noah");
    assert_eq!(members.read_with(cx, |m, _| m.shown()[0]), "noah");
    tab_to(cx, "button:Kick");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Kick");
    press(cx, "enter");
    assert!(!members.read_with(cx, |m, _| m.shown()).contains(&"noah"));
    assert_eq!(members.read_with(cx, |m, cx| m.total(cx)), 1_283);
    assert_eq!(
        admin(&view, cx, |a| a.log[0].action.to_string()),
        "Kicked member"
    );

    // You (the owner) can't be acted on.
    let search = members.read_with(cx, |m, cx| m.focus_handle(cx));
    cx.update(|window, cx| window.focus(&search, cx));
    cx.simulate_keystrokes("secondary-a backspace");
    type_in(cx, "ada");
    assert_eq!(
        members.read_with(cx, |m, _| m.active().map(|p| p.id)),
        Some("ada")
    );
    tab_to(cx, "button:Roles: Roles");
    tab(cx);
    assert_ne!(focused(cx), "button:Time out", "disabled: skipped");
}

#[gpui::test]
fn invites_are_created_and_revoked(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.invites", cx);
    let invites = cx.update(|_, cx| view.read(cx).pages.invites.clone());
    assert_eq!(focused(cx), "button:Create invite");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Expires after: 7 days");
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: No limit");
    press(cx, "enter");
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Max uses: 1 use");
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Create");
    press(cx, "enter");
    let first = invites.read_with(cx, |v, _| v.invites()[0].clone());
    assert_eq!(first.code.as_ref(), "kz-N3vH");
    assert_eq!(first.uses_label(), "0 / 1");
    assert_eq!(first.expires.as_ref(), "In 7 days");
    assert_eq!(focused(cx), "button:Copy link");
    press(cx, "enter");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(
        copied.as_deref(),
        Some("https://chat.example.org/invite/kz-N3vH")
    );

    // Revoke (asks first).
    tab(cx);
    assert_eq!(focused(cx), "button:Revoke kz-N3vH");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Revoke invite");
    press(cx, "enter");
    assert_eq!(
        invites.read_with(cx, |v, _| v.codes()),
        ["kz-Q4mR", "kz-W7dK", "kz-p2Lx"]
    );
    assert_eq!(
        admin(&view, cx, |a| a.log[0].action.to_string()),
        "Revoked invite"
    );
}

// ── a real workspace's invites (slice 4.2) ──────────────────────────────────

/// The mock server, refusing the first `fail` invite lists (a server that
/// is down for a moment).
struct Refusing {
    inner: MockBackend,
    fail: usize,
    refused: HashSet<CommandId>,
}

const BUSY: &str = "The server is busy. Try again in a minute.";

impl Backend for Refusing {
    fn send(&mut self, command: Command, now: Instant) -> CommandId {
        let fetch = matches!(command, Command::FetchInvites { .. });
        let id = self.inner.send(command, now);
        if fetch && self.fail > 0 {
            self.fail -= 1;
            self.refused.insert(id);
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Instant) {
        self.inner.resend(id, command, now);
    }

    fn poll(&mut self, now: Instant) -> Vec<Event> {
        self.inner
            .poll(now)
            .into_iter()
            .map(|e| match e {
                Event::Reply(id, _) if self.refused.remove(&id) => {
                    Event::Reply(id, Err(BackendError::Server(BUSY.into())))
                }
                e => e,
            })
            .collect()
    }

    fn next_wake(&self) -> Option<Instant> {
        self.inner.next_wake()
    }

    fn status(&self) -> Status {
        self.inner.status()
    }
}

/// Lets the server answer.
fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

/// Signs in to `backend` (standing in for the server), makes a workspace
/// of `kind` there with `invites` invites, and opens its settings at
/// Invites. `None`: a workspace the server doesn't let you manage.
fn open_server(
    backend: Box<dyn Backend>,
    kind: Option<WorkspaceKind>,
    invites: usize,
    cx: &mut TestAppContext,
) -> (
    Entity<WorkspaceSettings>,
    Entity<Invites>,
    &mut VisualTestContext,
) {
    let session = cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        kizuna_ui_kit::shortcuts::register(cx, shortcuts());
        kizuna_ui_kit::shortcuts::apply(cx);
        kizuna_session::init_as_server(backend, cx)
    });
    let made = Rc::new(RefCell::new(None));
    let seen = made.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, e: &SessionEvent, _| {
            if let SessionEvent::Reply(_, Ok(Reply::WorkspaceCreated(w))) = e {
                *seen.borrow_mut() = Some(w.clone());
            }
        })
    });
    let workspace = match kind {
        Some(kind) => {
            session.update(cx, |s, cx| s.create_workspace("Garden", kind, cx));
            cx.executor().advance_clock(Duration::from_millis(300));
            cx.run_until_parked();
            let w: Workspace = made.borrow().clone().expect("a workspace");
            for _ in 0..invites {
                session.update(cx, |s, cx| s.create_invite(w.id.clone(), 3_600, 5, cx));
                cx.executor().advance_clock(Duration::from_millis(300));
                cx.run_until_parked();
            }
            w
        }
        None => Workspace {
            id: "0192e0a0-0000-7000-8000-00000000000b".into(),
            slug: "elsewhere".into(),
            name: "Elsewhere".into(),
            kind: WorkspaceKind::Team,
            owner_id: "someone".into(),
            default_channel: None,
            member_count: 3,
            created_at_ms: 1,
            joined_at_ms: 1,
            visibility: kizuna_session::WorkspaceVisibility::Private,
        },
    };
    let (view, cx) = cx.add_window_view(|window, cx| {
        WorkspaceSettings::for_server_workspace(&workspace, window, cx)
    });
    let shown = view.update_in(cx, |v, w, cx| v.select("admin.invites", w, cx));
    assert!(shown);
    cx.run_until_parked();
    let page = cx.update(|_, cx| view.read(cx).pages.invites.clone());
    (view, page, cx)
}

/// Into the Invites page (Enter on the navigation).
fn enter_invites(view: &Entity<WorkspaceSettings>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    press(cx, "enter");
}

#[gpui::test]
fn a_real_workspace_s_invites_load(cx: &mut TestAppContext) {
    let backend = Box::new(MockBackend::connected());
    let (view, page, cx) = open_server(backend, Some(WorkspaceKind::Team), 2, cx);
    assert!(page.read_with(cx, |p, _| p.loading()));
    assert!(cx.debug_bounds("admin.invites:loading").is_some());
    wait(cx);
    assert!(!page.read_with(cx, |p, _| p.loading()));
    assert!(cx.debug_bounds("admin.invites:populated").is_some());
    let list = page.read_with(cx, |p, _| p.invites().to_vec());
    assert_eq!(list.len(), 2);
    let first = &list[0];
    assert_eq!(first.code.len(), 12, "canonical");
    assert_eq!(
        first.shown.as_ref(),
        kizuna_session::invites::display_code(&first.code)
    );
    assert_eq!(first.by.as_ref(), mock::person_by_id(mock::ME).name);
    assert_eq!(first.uses_label(), "0 / 5");
    assert_eq!(first.expires.as_ref(), "In 1 hour");
    // The real name, not the sample's.
    let title = cx.update(|_, cx| view.read(cx).name.clone());
    assert_eq!(title.as_deref(), Some("Garden"));
}

#[gpui::test]
fn a_new_invite_starts_from_the_kind_s_defaults_and_goes_on_top(cx: &mut TestAppContext) {
    let backend = Box::new(MockBackend::connected());
    let (view, page, cx) = open_server(backend, Some(WorkspaceKind::Team), 1, cx);
    wait(cx);
    let before = page.read_with(cx, |p, _| p.codes());
    enter_invites(&view, cx);
    assert_eq!(focused(cx), "button:Create invite");
    press(cx, "enter");
    // A team: 7 days, 25 people.
    assert_eq!(focused(cx), "button:Expires after: 7 days");
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: 25 uses");
    tab(cx);
    tab(cx);
    assert_eq!(focused(cx), "button:Create");
    press(cx, "enter");
    assert_eq!(page.read_with(cx, |p, _| p.codes()), before, "not yet");
    wait(cx);
    let list = page.read_with(cx, |p, _| p.invites().to_vec());
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].code, before[0].as_str());
    let made = &list[0];
    assert_eq!(made.uses_label(), "0 / 25");
    assert_eq!(made.expires.as_ref(), "In 7 days");
    assert_eq!(focused(cx), "button:Copy link");
    press(cx, "enter");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(
        copied.as_deref(),
        Some(format!("http://127.0.0.1:9/invite/{}", made.shown).as_str())
    );
}

#[gpui::test]
fn a_community_s_invites_have_no_limit(cx: &mut TestAppContext) {
    let backend = Box::new(MockBackend::connected());
    let (_view, page, cx) = open_server(backend, Some(WorkspaceKind::Community), 0, cx);
    wait(cx);
    assert_eq!(page.read_with(cx, |p, _| p.choices()), (604_800, 0));
    // Nothing yet: the empty state offers the first one.
    assert!(cx.debug_bounds("admin.invites:empty").is_some());
    let create = page.read_with(cx, |p, cx| p.focus_handle(cx));
    cx.update(|window, cx| window.focus(&create, cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "button:Create invite");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Expires after: 7 days");
    tab(cx);
    assert_eq!(focused(cx), "button:Max uses: No limit");
}

#[gpui::test]
fn a_real_invite_is_revoked_after_asking(cx: &mut TestAppContext) {
    let backend = Box::new(MockBackend::connected());
    let (view, page, cx) = open_server(backend, Some(WorkspaceKind::Team), 2, cx);
    wait(cx);
    let list = page.read_with(cx, |p, _| p.invites().to_vec());
    enter_invites(&view, cx);
    tab_to(cx, &format!("button:Revoke {}", list[0].shown));
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    assert_eq!(focused(cx), "button:Revoke invite");
    press(cx, "enter");
    assert_eq!(page.read_with(cx, |p, _| p.invites().len()), 2, "not yet");
    wait(cx);
    assert_eq!(
        page.read_with(cx, |p, _| p.codes()),
        [list[1].code.to_string()]
    );
    assert_eq!(
        page.read_with(cx, |p, _| p.notice().map(str::to_owned)),
        Some(format!("Invite {} revoked.", list[0].shown))
    );
    assert!(cx.debug_bounds("invites-notice").is_some());
    // The server agrees.
    page.update(cx, |p, cx| p.refetch(cx));
    wait(cx);
    assert_eq!(page.read_with(cx, |p, _| p.invites().len()), 1);
    // The sample audit log isn't written to.
    assert!(!admin(&view, cx, |a| a.log[0].action.contains("invite")));
}

#[gpui::test]
fn a_refused_invite_says_why(cx: &mut TestAppContext) {
    // A workspace the server doesn't let you manage.
    let backend = Box::new(MockBackend::connected());
    let (view, page, cx) = open_server(backend, None, 0, cx);
    wait(cx);
    enter_invites(&view, cx);
    assert_eq!(focused(cx), "button:Create invite");
    press(cx, "enter");
    tab_to(cx, "button:Create");
    press(cx, "enter");
    wait(cx);
    assert!(page.read_with(cx, |p, _| p.invites().is_empty()));
    assert_eq!(
        page.read_with(cx, |p, _| p.notice().map(str::to_owned)),
        Some("Couldn't create the invite: You can't manage invites in this workspace.".into())
    );
    assert!(cx.debug_bounds("invites-error").is_some());
}

#[gpui::test]
fn invites_that_fail_to_load_can_be_retried(cx: &mut TestAppContext) {
    let backend = Box::new(Refusing {
        inner: MockBackend::connected(),
        fail: 1,
        refused: HashSet::new(),
    });
    let (view, page, cx) = open_server(backend, Some(WorkspaceKind::Team), 1, cx);
    wait(cx);
    assert!(cx.debug_bounds("admin.invites:error").is_some());
    assert!(cx.debug_bounds("invites-error").is_some());
    assert_eq!(
        page.read_with(cx, |p, _| p.notice().map(str::to_owned)),
        Some(format!("Couldn't load invites: {BUSY}"))
    );
    enter_invites(&view, cx);
    tab_to(cx, "button:Retry");
    press(cx, "enter");
    wait(cx);
    assert!(cx.debug_bounds("admin.invites:populated").is_some());
    assert_eq!(page.read_with(cx, |p, _| p.invites().len()), 1);
    assert!(page.read_with(cx, |p, _| p.notice().is_none()));
}

#[test]
fn expiry_reads_in_words() {
    const MINUTE: i64 = 60_000;
    let now = 1_000_000_000;
    assert_eq!(expires_in(None, now), "Never");
    assert_eq!(
        expires_in(Some(now + 30 * MINUTE - 5), now),
        "In 30 minutes"
    );
    assert_eq!(expires_in(Some(now + 60 * MINUTE - 5), now), "In 1 hour");
    assert_eq!(expires_in(Some(now + 23 * 60 * MINUTE), now), "In 23 hours");
    assert_eq!(
        expires_in(Some(now + 24 * 60 * MINUTE - 5), now),
        "In 1 day"
    );
    assert_eq!(
        expires_in(Some(now + 7 * 24 * 60 * MINUTE - 5), now),
        "In 7 days"
    );
    assert_eq!(expires_in(Some(now + 10), now), "In 1 minute");
    assert_eq!(expires_in(Some(now - 10), now), "Expired");
}

#[gpui::test]
fn moderation_sets_slow_mode_and_unbans(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.moderation", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.moderation.clone());
    assert_eq!(
        page.read_with(cx, |p, _| p.slow_mode("general")),
        "30 seconds"
    );
    assert_eq!(
        focused(cx),
        "button:Slow mode in #announcements: Off",
        "#announcements"
    );
    tab(cx);
    assert_eq!(focused(cx), "button:Slow mode in #general: 30 seconds");
    press(cx, "enter");
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(page.read_with(cx, |p, _| p.slow_mode("general")), "1 hour");

    tab_to(cx, "switch:Filter listed words");
    press(cx, "space");
    assert_eq!(page.read_with(cx, |p, _| p.automod()), (true, true));
    tab(cx);
    assert_eq!(focused(cx), "field:Listed words");

    tab_to(cx, "button:Unban promo.deals");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Cancel");
    tab(cx);
    press(cx, "enter");
    assert_eq!(
        page.read_with(cx, |p, cx| p.banned(cx)),
        ["quick.cash", "spam.relay"]
    );
}

#[gpui::test]
fn the_audit_log_filters_and_opens_entries(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.audit-log", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.audit.clone());
    assert_eq!(focused(cx), "button:Actor: Anyone");
    tab(cx);
    assert_eq!(focused(cx), "button:Action: All actions");
    tab(cx);
    assert_eq!(focused(cx), "list:Audit log");
    assert_eq!(page.read_with(cx, |p, cx| p.count(cx)), 40);

    // Enter opens an entry's details, and closes them.
    press(cx, "enter");
    assert!(page.read_with(cx, |p, cx| p.active_open(cx)));
    assert!(cx.debug_bounds("audit-detail-0").is_some());
    press(cx, "enter");
    assert!(cx.debug_bounds("audit-detail-0").is_none());
    key(cx, "down");
    press(cx, "enter");
    let entry = page.read_with(cx, |p, cx| p.active_entry(cx)).unwrap();
    assert_eq!(entry.1, "Timed out member");
    assert!(cx.debug_bounds("audit-detail-1").is_some());

    // Only Ada's.
    back(cx);
    back(cx);
    assert_eq!(focused(cx), "button:Actor: Anyone");
    press(cx, "enter");
    key(cx, "down");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Actor: Ada Okafor");
    let ada = admin(&view, cx, |a| {
        a.log.iter().filter(|e| e.actor == "ada").count()
    });
    assert_eq!(page.read_with(cx, |p, cx| p.count(cx)), ada);
}

#[gpui::test]
fn retention_overrides_are_added_and_removed(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.retention", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.retention.clone());
    assert_eq!(focused(cx), "button:Workspace default: 1 year");
    assert_eq!(
        page.read_with(cx, |p, _| p.overrides()),
        [("random", "30 days"), ("deploys", "90 days")]
    );
    tab_to(cx, "button:Add override");
    press(cx, "enter");
    assert_eq!(
        page.read_with(cx, |p, _| p.overrides())[2],
        ("announcements", "90 days")
    );
    tab_to(cx, "button:Remove #random");
    press(cx, "enter");
    assert_eq!(page.read_with(cx, |p, _| p.overrides().len()), 2);
    assert_eq!(focused(cx), "button:Add override");
}

#[gpui::test]
fn legal_holds_are_created_and_released(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.legal-holds", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.holds.clone());
    tab_to(cx, "button:Release Vendor dispute 2026");
    press(cx, "enter");
    tab(cx);
    press(cx, "enter");
    assert!(!page.read_with(cx, |p, _| p.holds()[0].active));

    tab_to(cx, "field:Hold name");
    type_in(cx, "Office move");
    tab_to(cx, "button:Add custodian");
    press(cx, "enter");
    key(cx, "down");
    press(cx, "enter");
    tab_to(cx, "button:Create hold");
    press(cx, "enter");
    let hold = page.read_with(cx, |p, _| p.holds()[0].clone());
    assert_eq!(hold.name.as_ref(), "Office move");
    assert_eq!(hold.custodians, ["mei"]);
    assert!(hold.active);
    assert_eq!(focused(cx), "field:Hold name", "ready for another");
}

#[gpui::test]
fn ediscovery_exports_become_ready(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.ediscovery", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.ediscovery.clone());
    assert_eq!(focused(cx), "button:From: 1 Nov 2026");
    tab_to(cx, "option:JSON");
    key(cx, "down");
    assert_eq!(page.read_with(cx, |p, _| p.format()), "EML");
    tab(cx);
    assert_eq!(focused(cx), "button:Start export");
    press(cx, "enter");
    let first = page.read_with(cx, |p, _| p.exports()[0].clone());
    assert_eq!(first.name.as_ref(), "Export 1");
    assert_eq!(first.format, "EML");
    assert!(!first.ready());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    assert!(page.read_with(cx, |p, _| p.exports()[0].ready()));
    assert_eq!(page.read_with(cx, |p, _| p.exports().len()), 3);
}

#[gpui::test]
fn webhooks_are_added_and_removed(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    show(&view, "admin.integrations", cx);
    let page = cx.update(|_, cx| view.read(cx).pages.integrations.clone());
    assert_eq!(focused(cx), "switch:Release notes on");
    press(cx, "space");
    assert!(!page.read_with(cx, |p, _| p.integrations()[0].enabled));
    tab_to(cx, "field:Webhook name");
    type_in(cx, "Build status");
    tab_to(cx, "button:Add webhook");
    press(cx, "enter");
    assert_eq!(
        page.read_with(cx, |p, _| p.fresh_url()).as_deref(),
        Some("https://chat.example.org/hooks/deploys/Zq81mT4cXw")
    );
    assert_eq!(focused(cx), "button:Copy");
    press(cx, "enter");
    assert_eq!(focused(cx), "button:Copied");

    cx.update(|window, cx| {
        let h = page.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    tab_to(cx, "button:Remove Build status");
    press(cx, "enter");
    tab(cx);
    press(cx, "enter");
    assert_eq!(page.read_with(cx, |p, _| p.integrations().len()), 3);
}

#[gpui::test]
fn agents_hand_over_to_the_shell(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (seen, _sub) = events(&view, cx);
    show(&view, "admin.agents", cx);
    assert_eq!(focused(cx), "button:Open agent console");
    press(cx, "enter");
    tab(cx);
    assert_eq!(focused(cx), "button:Connect an agent");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [AdminEvent::OpenAgents, AdminEvent::ConnectAgent]
    );
    tab(cx);
    assert_eq!(focused(cx), "button:Pause Release assistant");
    press(cx, "enter");
    let page = cx.update(|_, cx| view.read(cx).pages.agents.clone());
    assert!(!page.read_with(cx, |p, _| p.agents()[0].active));
}

#[gpui::test]
fn every_state_draws_its_own_frame(cx: &mut TestAppContext) {
    use kizuna_ui_kit::screen::{ScreenState, set_state};
    let (view, cx) = open(cx);
    for state in [
        ScreenState::Loading,
        ScreenState::PermissionDenied,
        ScreenState::Offline,
    ] {
        cx.update(|_, cx| set_state(state, cx));
        for s in SCREENS {
            view.update_in(cx, |v, w, cx| v.select(s.id, w, cx));
            cx.run_until_parked();
            let selector: &'static str =
                Box::leak(format!("{}:{}", s.id, state.id()).into_boxed_str());
            assert!(cx.debug_bounds(selector).is_some(), "{selector}");
        }
    }
}
