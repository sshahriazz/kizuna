//! Settings' models (S17): each page's rows and states from the engine, rebuilt only by the
//! topics it names, with their words.

use std::sync::Arc;

use kizuna_client_core::backend::audit::{AuditPage, SecurityKind, actions};
use kizuna_client_core::backend::compliance::{DataRequestKind, DataRequestStatus, limits};
use kizuna_client_core::backend::preferences::{Identity, Mode};
use kizuna_client_core::backend::{
    AuditEntry, AuditReply, ComplianceReply, DataRequest, DeviceSession, Event, IdentityReply,
    PersonId, Platform, Profile, Push, Reply, Workspace, WorkspaceAbout, WorkspaceKind,
    WorkspaceVisibility,
};
use kizuna_client_core::mock::ME_ID;
use kizuna_client_engine::{ComplianceIntent, Engine, Intent, Outcome};

use super::accessibility::{AccessibilityArgs, AccessibilityModel};
use super::appearance;
use super::privacy::{Download, Erasure, Export, PrivacyArgs, PrivacyModel};
use super::security::{SecurityArgs, SecurityModel};
use super::sessions::{SessionsArgs, SessionsModel};
use super::{GROUPS, Loading, Page, words};
use crate::channel::Calendar;
use crate::tests::{Script, engine, id, live_engine, now};
use crate::{Memo, Refresh};

/// 2026-12-08 12:00 UTC.
const NOON: i64 = 1_796_731_200_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn calendar() -> Arc<Calendar> {
    Arc::new(Calendar::default())
}

fn sent(outcome: Outcome) -> kizuna_client_core::backend::CommandId {
    match outcome {
        Outcome::Sent(id) => id,
        other => panic!("nothing went: {other:?}"),
    }
}

fn answer(engine: &mut Engine, script: &Script, intent: Intent, reply: Reply) {
    let asked = sent(engine.handle(intent, now()));
    script.say(Event::Reply(asked, Ok(reply)));
    engine.poll(now());
}

fn session(name: &str, last_seen_at_ms: i64, is_current: bool) -> DeviceSession {
    DeviceSession {
        id: id(name),
        device_name: name.into(),
        platform: Platform::Macos,
        app_version: "0.4.2".into(),
        place: "Lagos, Nigeria".into(),
        last_seen_at_ms,
        is_current,
    }
}

#[test]
fn the_pages_come_in_their_groups_in_order() {
    let grouped: Vec<Page> = GROUPS
        .iter()
        .flat_map(|(_, pages)| pages.iter().copied())
        .collect();
    assert_eq!(grouped, Page::ALL);
    assert_eq!(Page::Sessions.title(), "Sessions and devices");
    assert_eq!(Page::Keybindings.index(), 7);
}

#[test]
fn sessions_list_this_device_first_and_say_when_each_was_used() {
    let (mut engine, script) = live_engine();
    let args = SessionsArgs {
        now_ms: NOON,
        calendar: calendar(),
    };
    let mut memo = Memo::<SessionsModel>::new(&engine, args.clone());
    assert_eq!(memo.model().state, Loading::Loading);
    let list = vec![
        session("MacBook Pro", NOON - 3 * HOUR, true),
        session("iPhone", NOON - 2 * HOUR, false),
        session("Framework", NOON - 3 * DAY, false),
    ];
    answer(
        &mut engine,
        &script,
        Intent::FetchSessions,
        Reply::Identity(IdentityReply::Sessions(list)),
    );
    assert_eq!(memo.refresh(&engine, &args), Refresh::Changed);
    let m = memo.model();
    assert_eq!(m.state, Loading::Ready);
    assert_eq!(m.others, 2);
    let rows: Vec<(&str, &str)> = m
        .rows
        .iter()
        .map(|r| (r.device.as_str(), r.seen.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("MacBook Pro", words::ACTIVE_NOW),
            ("iPhone", "2 hours ago"),
            ("Framework", "3 days ago")
        ]
    );
    assert_eq!(
        m.rows[0].label,
        "MacBook Pro, Kizuna 0.4.2 for macOS, Lagos, Nigeria, Active now, this device"
    );
    assert_eq!(m.rows[1].revoke_label, "Revoke iPhone");
    assert!(m.others_body.starts_with("Your 2 other sessions"));
    // Another topic moving doesn't rebuild it.
    script.say(Event::Pushed(Push::ProfileUpdated(Profile::new(
        ME_ID, "ada", "Ada",
    ))));
    engine.poll(now());
    assert_eq!(memo.refresh(&engine, &args), Refresh::Current);
}

fn entry(name: &str, at: i64, action: &str, kind: SecurityKind, count: u32) -> AuditEntry {
    let mut e = AuditEntry::new(id(name), at, action);
    e.kind = Some(kind);
    e.count = count;
    e.device = "MacBook Pro".into();
    e.place = "Lagos, Nigeria".into();
    e
}

#[test]
fn security_activity_says_what_when_and_where() {
    let (mut engine, script) = engine();
    let args = SecurityArgs {
        now_ms: NOON,
        calendar: calendar(),
    };
    let mut memo = Memo::<SecurityModel>::new(&engine, args.clone());
    assert!(!memo.model().shown);
    let page = AuditPage {
        entries: vec![
            entry(
                "in",
                NOON - HOUR,
                actions::SIGNED_IN,
                SecurityKind::SignIn,
                1,
            ),
            entry(
                "failed",
                NOON - 13 * HOUR,
                actions::SIGN_IN_FAILED,
                SecurityKind::FailedSignIn,
                3,
            ),
        ],
        more: true,
        total: 2,
    };
    let intent = Intent::Compliance(ComplianceIntent::FetchSecurityActivity { kinds: Vec::new() });
    answer(
        &mut engine,
        &script,
        intent,
        Reply::Audit(AuditReply::Events(page)),
    );
    memo.refresh(&engine, &args);
    let m = memo.model();
    assert_eq!((m.state, m.filter, m.more), (Loading::Ready, None, true));
    assert_eq!(
        m.rows[0].label,
        "Signed in, Today at 11:00, MacBook Pro, Lagos, Nigeria"
    );
    assert_eq!(m.rows[1].what, "3 failed sign-ins");
    assert_eq!(m.rows[1].when, "Yesterday at 23:00");
    assert_eq!(
        m.rows[1].not_me_label,
        "This wasn't me: 3 failed sign-ins, Yesterday at 23:00"
    );
    assert_eq!(
        super::security::filters().len(),
        1 + SecurityKind::ALL.len()
    );
}

fn request(name: &str, kind: DataRequestKind, status: DataRequestStatus) -> DataRequest {
    DataRequest {
        id: id(name),
        kind,
        status,
        requested_at_ms: NOON - DAY,
        due_at_ms: NOON + 29 * DAY,
        grace_ends_at_ms: None,
        completed_at_ms: None,
        download_expires_at_ms: None,
        size_bytes: 0,
    }
}

fn privacy_args() -> PrivacyArgs {
    PrivacyArgs {
        now_ms: NOON,
        calendar: calendar(),
    }
}

#[test]
fn privacy_shows_the_newest_export_and_a_scheduled_deletion() {
    let (mut engine, script) = engine();
    let mut memo = Memo::<PrivacyModel>::new(&engine, privacy_args());
    assert_eq!(memo.model().export, Export::None);
    let mut ready = request("ready", DataRequestKind::Export, DataRequestStatus::Ready);
    ready.download_expires_at_ms = Some(NOON + 6 * DAY);
    ready.size_bytes = 12_400_000;
    let mut erasure = request(
        "erase",
        DataRequestKind::Erasure,
        DataRequestStatus::Scheduled,
    );
    erasure.grace_ends_at_ms = Some(NOON + 30 * DAY);
    let intent = Intent::Compliance(ComplianceIntent::FetchDataRequests);
    let reply = Reply::Compliance(ComplianceReply::Requests(vec![ready, erasure]));
    answer(&mut engine, &script, intent, reply);
    memo.refresh(&engine, &privacy_args());
    let m = memo.model();
    assert_eq!(m.state, Loading::Ready);
    let Export::Ready {
        until,
        size,
        download,
        ..
    } = &m.export
    else {
        panic!("ready: {:?}", m.export)
    };
    assert_eq!(
        (until.as_str(), size.as_str()),
        ("until 14 December 2026", "12.4 MB")
    );
    assert_eq!(*download, None::<Download>);
    assert_eq!(
        m.erasure,
        Erasure::Scheduled {
            words:
                "Your account will be deleted on 7 January 2027. Until then you can undo this here."
                    .into(),
            undoable: true,
        }
    );
    assert!(m.delete_body.contains("7 January 2027"));
}

fn workspace(name: &str, display: &str, owner: PersonId, member_count: u32) -> Workspace {
    Workspace {
        id: id(name),
        slug: name.into(),
        name: display.into(),
        kind: WorkspaceKind::Team,
        owner_id: owner,
        default_channel: None,
        member_count,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

#[test]
fn deleting_waits_for_shared_workspaces_you_own() {
    let (mut engine, script) = engine();
    let studio = workspace("studio", "Studio", ME_ID, 4);
    let alone = workspace("alone", "Just me", ME_ID, 1);
    let theirs = workspace("theirs", "Theirs", id("someone"), 4);
    for w in [studio, alone, theirs] {
        script.say(Event::Pushed(Push::WorkspaceCreated(w)));
    }
    engine.poll(now());
    let m = Memo::<PrivacyModel>::new(&engine, privacy_args())
        .model()
        .clone();
    assert_eq!(
        m.owner_first.as_deref(),
        Some(limits::owner_first(&["Studio"]).as_str())
    );
}

#[test]
fn reduce_motion_follows_the_os_and_announcing_is_on_by_default() {
    let (engine, _) = engine();
    let off = Memo::<AccessibilityModel>::new(
        &engine,
        AccessibilityArgs {
            os_reduce_motion: false,
            reduce_motion: false,
            ..AccessibilityArgs::default()
        },
    );
    let m = off.model();
    assert!(!m.reduce_motion && !m.reduce_motion_locked && m.announce);
    let os = Memo::<AccessibilityModel>::new(
        &engine,
        AccessibilityArgs {
            os_reduce_motion: true,
            reduce_motion: false,
            ..AccessibilityArgs::default()
        },
    );
    let m = os.model();
    assert!(m.reduce_motion && m.reduce_motion_locked);
    assert_eq!(m.reduce_motion_about, words::REDUCE_MOTION_OS);
}

#[test]
fn underline_links_and_focus_rings_show_what_this_device_applies_and_send_one_field() {
    use super::accessibility::{
        focus_rings, set_focus_rings, set_underline_links, underline_links,
    };
    let (engine, _) = engine();
    let m = Memo::<AccessibilityModel>::new(&engine, AccessibilityArgs::default())
        .model()
        .clone();
    assert!(!m.underline_links && !m.focus_rings, "off by default");
    let on = Memo::<AccessibilityModel>::new(
        &engine,
        AccessibilityArgs {
            underline_links: true,
            focus_rings: true,
            ..AccessibilityArgs::default()
        },
    );
    assert!(on.model().underline_links && on.model().focus_rings);

    let mut prefs = kizuna_client_core::backend::Preferences::default();
    assert!(
        !underline_links(&prefs) && !focus_rings(&prefs),
        "not set: off"
    );
    prefs.0.underline_links = Some(true);
    prefs.0.focus_rings = Some(true);
    assert!(underline_links(&prefs) && focus_rings(&prefs));

    let p = set_underline_links(true);
    assert_eq!(p.set.underline_links, Some(true));
    assert_eq!(p.set.focus_rings, None, "one field");
    let p = set_focus_rings(false);
    assert_eq!(p.set.focus_rings, Some(false));
    assert_eq!(p.set.underline_links, None);
}

#[test]
fn appearance_changes_set_one_field_each() {
    let p = appearance::set_identity(Identity::Sumi);
    assert_eq!(p.set.identity, Some(i32::from(Identity::Sumi)));
    assert_eq!(p.set.mode, None);
    assert_eq!(
        appearance::set_mode(Mode::Dark).set.mode,
        Some(i32::from(Mode::Dark))
    );
    assert_eq!(appearance::text_size_index(112), 2);
    assert_eq!(appearance::text_size_label(110), "110 %");
    let keys = appearance::set_keys("app.quit", "secondary-w");
    assert_eq!(
        keys.set.keybindings.get("app.quit").map(String::as_str),
        Some("secondary-w")
    );
    assert_eq!(
        appearance::IDENTITIES[0].0,
        Identity::Matsuri,
        "the default first"
    );
}

#[test]
fn sizes_read_as_people_say_them() {
    use super::privacy::size;
    assert_eq!(size(512), "512 bytes");
    assert_eq!(size(820_000), "820 KB");
    assert_eq!(size(12_400_000), "12.4 MB");
    assert_eq!(size(1_250_000_000), "1.2 GB");
    assert!(super::privacy::confirms("  Delete My Account "));
}
