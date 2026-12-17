//! Workspaces (S12): the workspace menu's model (the head's name, what each
//! item may do, the owner who can't leave, asking for your rights), and the
//! "Create a workspace" page (the server's policy, the create and the join
//! forms).

use kizuna_client_core::backend::invites::{CODE_CHARACTERS, CODE_SHAPE};
use kizuna_client_core::backend::{
    AccessReply, ApiError, ChannelRef, DirectoryReply, EffectivePermissions, ErrorCode, Push,
    Workspace, WorkspaceAbout, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::retry::HOLD_MAX;
use kizuna_client_engine::{AccessIntent, Topic};

use super::*;
use crate::workspaces::create::{self, CreateAccess, CreateForm, JoinForm, NewWorkspaceModel};
use crate::workspaces::menu::{self, WorkspaceMenuArgs, WorkspaceMenuModel};
use crate::{Memo, Refresh};

pub(super) fn workspace(name: &str, kind: WorkspaceKind) -> Workspace {
    Workspace {
        id: id(name),
        slug: name.into(),
        name: name.into(),
        kind,
        owner_id: id("owner"),
        default_channel: Some(ChannelRef {
            id: id("general"),
            name: "general".into(),
        }),
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

fn joined(engine: &mut Engine, script: &Script, workspace: Workspace) {
    script.say(Event::Pushed(Push::WorkspaceCreated(workspace)));
    engine.poll(now());
}

/// Asks for your rights in `workspace`; the fetch's id.
fn ask_permissions(engine: &mut Engine, workspace: WorkspaceId) -> CommandId {
    let intent = Intent::Access(AccessIntent::FetchPermissions { workspace });
    let Outcome::Sent(id) = engine.handle(intent, now()) else {
        panic!("a fetch is always sent")
    };
    engine.poll(now());
    id
}

/// Your rights in `workspace`: owner or not, and the capabilities named.
fn permissions(workspace: WorkspaceId, owner: bool, capabilities: &[&str]) -> Reply {
    Reply::Access(AccessReply::Permissions(EffectivePermissions {
        workspace,
        owner,
        my_position: 1,
        capabilities: capabilities.iter().map(|c| (*c).to_owned()).collect(),
        denied: Vec::new(),
        channels: Vec::new(),
    }))
}

fn args(name: &str) -> WorkspaceMenuArgs {
    WorkspaceMenuArgs {
        workspace: Some(id(name)),
    }
}

#[test]
fn the_head_names_the_open_workspace_as_its_menu_button() {
    let (mut engine, script) = engine();
    joined(
        &mut engine,
        &script,
        workspace("Kizuna Core", WorkspaceKind::Team),
    );
    let mut memo = Memo::<WorkspaceMenuModel>::new(&engine, args("Kizuna Core"));
    let model = memo.model().clone();
    assert!(model.is_open());
    assert_eq!(model.name, "Kizuna Core");
    assert_eq!(model.kind, Some(WorkspaceKind::Team));
    assert_eq!(model.a11y_label, "Kizuna Core: workspace menu");
    assert_eq!(model.leave_title, "Leave Kizuna Core?");
    assert!(model.invite.enabled && model.leave.enabled);
    assert!(model.ask_permissions, "nobody asked for your rights yet");
    for topic in [
        Topic::Workspaces,
        Topic::People,
        Topic::Access(id("Kizuna Core")),
    ] {
        assert!(memo.stamp().covers(topic), "{topic:?}");
    }
    // None open (or not in the list yet): a menu button with nothing in it.
    let none = WorkspaceMenuArgs { workspace: None };
    assert_eq!(memo.refresh(&engine, &none), Refresh::Changed);
    assert!(!memo.model().is_open());
    assert_eq!(memo.model().a11y_label, menu::MENU);
}

#[test]
fn your_rights_are_asked_once_and_say_why_invite_is_disabled() {
    let (mut engine, script) = engine();
    let team = workspace("team", WorkspaceKind::Team);
    joined(&mut engine, &script, team);
    let mut memo = Memo::<WorkspaceMenuModel>::new(&engine, args("team"));
    let asked = ask_permissions(&mut engine, ws());
    memo.refresh(&engine, &args("team"));
    assert!(!memo.model().ask_permissions, "on its way");
    assert!(memo.model().invite.enabled, "unknown: the server decides");
    script.say(Event::Reply(asked, Ok(permissions(ws(), false, &[]))));
    engine.poll(now());
    assert_eq!(memo.refresh(&engine, &args("team")), Refresh::Changed);
    let model = memo.model();
    assert!(!model.invite.enabled);
    assert_eq!(
        model.invite.reason.as_deref(),
        Some("Your roles don't allow this here.")
    );
    assert!(model.leave.enabled && !model.owner);
    assert!(!model.ask_permissions);
    // Allowed now.
    let again = ask_permissions(&mut engine, ws());
    script.say(Event::Reply(
        again,
        Ok(permissions(ws(), false, &[menu::MANAGE_INVITES])),
    ));
    engine.poll(now());
    memo.refresh(&engine, &args("team"));
    assert!(memo.model().invite.enabled && memo.model().invite.reason.is_none());
}

#[test]
fn the_owner_cant_leave_and_hears_why() {
    let (mut engine, script) = engine();
    // Before your rights arrive, the workspace's owner says it (the
    // simulation's person is you).
    let mut yours = workspace("team", WorkspaceKind::Team);
    yours.owner_id = kizuna_client_core::mock::ME_ID;
    joined(&mut engine, &script, yours);
    let mut memo = Memo::<WorkspaceMenuModel>::new(&engine, args("team"));
    assert!(memo.model().owner);
    assert!(!memo.model().leave.enabled);
    assert_eq!(
        memo.model().leave.reason.as_deref(),
        Some("Transfer ownership before you leave.")
    );
    // Your rights, once known, decide.
    let asked = ask_permissions(&mut engine, ws());
    script.say(Event::Reply(asked, Ok(permissions(ws(), false, &[]))));
    engine.poll(now());
    memo.refresh(&engine, &args("team"));
    assert!(!memo.model().owner && memo.model().leave.enabled);
}

fn policy(engine: &mut Engine, script: &Script, answer: Result<WorkspacePolicy, ApiError>) {
    let Outcome::Sent(asked) = engine.handle(Intent::RefreshWorkspaces, now()) else {
        panic!("the list is fetched")
    };
    engine.poll(now());
    let reply = answer
        .map(|policy| {
            Reply::Directory(DirectoryReply::MyWorkspaces {
                workspaces: Vec::new(),
                policy,
            })
        })
        .map_err(Into::into);
    script.say(Event::Reply(asked, reply));
    engine.poll(now());
}

/// An engine signed in to a (scripted) server, polled once.
fn live_engine() -> (Engine, Script) {
    let script = Script(Rc::new(RefCell::new(Seen {
        last_id: 0,
        events: VecDeque::new(),
        status: Status::Connected {
            rtt: Duration::from_millis(10),
        },
    })));
    let account = StoredSession {
        token: "secret".into(),
        session_id: "session".into(),
        device_id: "device".into(),
        principal: Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            display_name: "Ada".into(),
            username_confirmed: true,
        },
    };
    let mode = Mode::Live {
        account: Some(account),
    };
    let mut engine = Engine::new(Box::new(script.clone()), mode);
    engine.poll(now());
    (engine, script)
}

#[test]
fn the_simulation_offers_the_form_at_once() {
    let (engine, _script) = engine();
    let memo = Memo::<NewWorkspaceModel>::new(&engine, ());
    assert_eq!(memo.model().access, CreateAccess::Allowed);
    assert!(!memo.model().ask_policy, "it has no policy to fetch");
}

#[test]
fn the_page_waits_for_the_servers_policy_before_offering_the_form() {
    let (mut engine, script) = live_engine();
    let mut memo = Memo::<NewWorkspaceModel>::new(&engine, ());
    assert_eq!(memo.model().access, CreateAccess::Checking);
    assert!(memo.model().ask_policy, "nobody asked yet: the view asks");
    // Longer than the engine holds a command to go again: it fails now.
    let failed = ApiError::new(ErrorCode::Unavailable, "The server is busy.")
        .with_retry_after(HOLD_MAX.saturating_mul(2));
    policy(&mut engine, &script, Err(failed));
    memo.refresh(&engine, &());
    assert_eq!(
        memo.model().access,
        CreateAccess::Unknown(
            "Couldn't check whether you can create workspaces: The server is busy.".into()
        )
    );
    assert!(!memo.model().ask_policy, "Try again asks, not the view");
    let admins = WorkspacePolicy {
        admins_only: true,
        may_create: false,
    };
    policy(&mut engine, &script, Ok(admins));
    memo.refresh(&engine, &());
    assert_eq!(memo.model().access, CreateAccess::Denied);
    let everyone = WorkspacePolicy {
        admins_only: false,
        may_create: true,
    };
    policy(&mut engine, &script, Ok(everyone));
    assert_eq!(memo.refresh(&engine, &()), Refresh::Changed);
    assert_eq!(memo.model().access, CreateAccess::Allowed);
    assert!(create::ADMINS_ONLY.starts_with("Only admins can create workspaces on this server."));
}

#[test]
fn creating_checks_the_name_then_opens_the_new_workspace() {
    let mut form = CreateForm::default();
    assert_eq!(form.kind(), WorkspaceKind::Team, "a team unless chosen");
    assert!(form.create("   ").is_none());
    let error = form.error.clone().expect("the rule broken");
    assert_eq!(error.text, "Give the workspace a name.");
    assert!(error.invalid && !error.retry);
    form.choose_kind(1);
    assert_eq!(form.kind_index(), 1);
    let (intent, name) = form.create("  Tea Circle ").expect("a name");
    assert_eq!(name, "Tea Circle");
    assert_eq!(
        intent,
        Intent::CreateWorkspace {
            name: "Tea Circle".into(),
            kind: WorkspaceKind::Community
        }
    );
    assert!(form.error.is_none(), "fixed: the error goes");
    form.sent(&Outcome::Sent(7));
    assert!(form.is_creating());
    assert!(form.create("Again").is_none(), "one create at a time");
    let other = Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(
        workspace("x", WorkspaceKind::Team),
    )));
    assert_eq!(form.answered(8, &other), None, "not this form's");
    let made = workspace("Tea Circle", WorkspaceKind::Community);
    let answer = Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(made)));
    assert_eq!(
        form.answered(7, &answer),
        Some((id("Tea Circle"), "Tea Circle".into()))
    );
    assert!(!form.is_creating());
    // Refused by the server: its words, and no Try again for a rule.
    form.create("Tea Circle");
    form.sent(&Outcome::Sent(9));
    let refused = ApiError::new(ErrorCode::Forbidden, "Only admins can create workspaces.");
    assert_eq!(form.answered(9, &Err(refused.into())), None);
    let error = form.error.clone().expect("the server's words");
    assert!(!error.retry && !error.invalid);
    assert_eq!(create::creating("Tea Circle"), "Creating Tea Circle…");
    assert_eq!(
        create::kind_hint(WorkspaceKind::Community),
        create::COMMUNITY_HINT
    );
}

#[test]
fn joining_reads_a_link_or_a_code_and_opens_the_workspace() {
    assert_eq!(
        JoinForm::check("8XK2-PQ7"),
        None,
        "unfinished is fine while typing"
    );
    assert_eq!(JoinForm::check("8XK2-PQ7M-4D9R-XX"), Some(CODE_SHAPE));
    assert_eq!(JoinForm::check("8XK2_PQ7M"), Some(CODE_CHARACTERS));
    let mut form = JoinForm::default();
    assert!(form.join("8XK2-PQ7M").is_none());
    assert_eq!(
        form.error.as_ref().map(|e| e.text.as_str()),
        Some(CODE_SHAPE)
    );
    let link = "https://chat.example.org/invite/8xk2-pq7m-4d9r";
    assert_eq!(
        form.join(link),
        Some(Intent::AcceptInvite {
            code: "8XK2PQ7M4D9R".into()
        })
    );
    form.sent(&Outcome::Sent(3));
    assert!(form.is_joining());
    let tea = workspace("Tea Circle", WorkspaceKind::Community);
    let answer = Ok(Reply::Directory(DirectoryReply::Joined(tea)));
    assert_eq!(
        form.answered(3, &answer),
        Some((id("Tea Circle"), "Tea Circle".into()))
    );
    // Gone, or used up: the server's words.
    form.join("8XK2PQ7M4D9R");
    form.sent(&Outcome::Sent(4));
    let gone = ApiError::new(ErrorCode::NotFound, "There's no invite with that code.");
    assert_eq!(form.answered(4, &Err(gone.into())), None);
    assert_eq!(
        form.error.as_ref().map(|e| e.text.as_str()),
        Some("There's no invite with that code.")
    );
    assert_eq!(create::joined("Tea Circle"), "Joined Tea Circle.");
}
