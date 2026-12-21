//! Identity's commands: the round trip, sessions, profiles, preferences
//! and layout, status, presence and finding people.

use kizuna_client_core::backend::{
    Command, CustomStatus, ErrorCode, IdentityCommand, IdentityReply, LayoutPatch, PersonId,
    Preferences, PreferencesPatch, PresenceChange, PresenceState, ProfilePatch, Push, Reply,
    RevokeTarget, WorkspaceKind,
};
use kizuna_contract_identity::preferences as wire;
use kizuna_contract_identity::{people, presence, profiles, sessions, status};

use super::{create, numbered, sorted, unknown, with_member};
use crate::Failure;
use crate::world::{Gap, World};
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "ping",
        covers: &["gateway.ping"],
        run: ping,
    },
    Scenario {
        name: "fetch_sessions",
        covers: &[sessions::FETCH_SESSIONS],
        run: fetch_sessions,
    },
    Scenario {
        name: "revoke_session",
        covers: &[sessions::REVOKE_SESSION],
        run: revoke_session,
    },
    Scenario {
        name: "fetch_profiles",
        covers: &[profiles::FETCH_PROFILES],
        run: fetch_profiles,
    },
    Scenario {
        name: "fetch_preferences",
        covers: &[wire::FETCH_PREFERENCES],
        run: fetch_preferences,
    },
    Scenario {
        name: "update_preferences",
        covers: &[wire::UPDATE_PREFERENCES],
        run: update_preferences,
    },
    Scenario {
        name: "update_profile",
        covers: &[profiles::UPDATE_PROFILE],
        run: update_profile,
    },
    Scenario {
        name: "set_status",
        covers: &[status::SET_STATUS],
        run: set_status,
    },
    Scenario {
        name: "update_layout",
        covers: &[wire::UPDATE_LAYOUT],
        run: update_layout,
    },
    Scenario {
        name: "set_presence",
        covers: &[presence::SET_PRESENCE],
        run: set_presence,
    },
    Scenario {
        name: "subscribe_presence",
        covers: &[presence::SUBSCRIBE_PRESENCE],
        run: subscribe_presence,
    },
    Scenario {
        name: "search_people",
        covers: &[people::SEARCH_PEOPLE],
        run: search_people,
    },
];

fn ping(w: &mut dyn World) -> Result<(), Failure> {
    let pong = w.me().reply(Command::Ping)?;
    same!(pong, Reply::Pong, "ping");
    Ok(())
}

fn fetch_sessions(w: &mut dyn World) -> Result<(), Failure> {
    let sessions = w.me().identity(IdentityCommand::FetchSessions)?;
    let sessions = want!(sessions, IdentityReply::Sessions(s) => s);
    let current = sessions.iter().filter(|s| s.is_current).count();
    same!(current, 1, "this device's session, once: {sessions:?}");
    ensure!(
        sessions.first().is_some_and(|s| s.is_current),
        "this device's session first: {sessions:?}"
    );
    Ok(())
}

fn revoke_session(w: &mut dyn World) -> Result<(), Failure> {
    w.sign_in_elsewhere()?;
    let sessions = w.me().identity(IdentityCommand::FetchSessions)?;
    let other = want!(sessions, IdentityReply::Sessions(s) => s)
        .into_iter()
        .find(|s| !s.is_current)
        .ok_or_else(|| Failure::new("no session but this one"))?;
    // Signing in elsewhere is heard here (`identity.session_opened`, the
    // server's); that's not this scenario's.
    w.me().forget_pushes();
    let one = || IdentityCommand::RevokeSessions(RevokeTarget::One(other.id));
    same!(
        w.me().identity(one())?,
        IdentityReply::SessionsRevoked(1),
        "revoking the other session"
    );
    w.me().expect_push("its session_revoked", |p| {
        matches!(p, Push::SessionRevoked { id } if *id == other.id).then_some(())
    })?;
    same!(
        w.me().identity(one())?,
        IdentityReply::SessionsRevoked(0),
        "revoking it again"
    );
    let left = w.me().identity(IdentityCommand::FetchSessions)?;
    let left = want!(left, IdentityReply::Sessions(s) => s);
    ensure!(
        left.iter().all(|s| s.id != other.id),
        "revoked, still listed: {left:?}"
    );
    Ok(())
}

fn fetch_profiles(w: &mut dyn World) -> Result<(), Failure> {
    let (_, co) = with_member(w, WorkspaceKind::Team)?;
    let stranger = w.stranger()?;
    let me = w.my_id();
    let asked = vec![me, co.id, stranger.id, unknown(), me];
    let got = w
        .me()
        .identity(IdentityCommand::FetchProfiles { ids: asked })?;
    let got = want!(got, IdentityReply::Profiles(p) => p);
    let mut seen = vec![me, co.id];
    if w.has(Gap::StrangersShow) {
        seen.push(stranger.id);
    }
    same!(
        sorted(got.iter().map(|p| p.id).collect()),
        sorted(seen),
        "the profiles the person may see, each once"
    );
    let too_many: Vec<PersonId> = (1..=profiles::PROFILES_MAX + 1).map(numbered).collect();
    w.me().refused(
        IdentityCommand::FetchProfiles { ids: too_many },
        ErrorCode::Invalid,
        profiles::TOO_MANY_PROFILES,
    )
}

fn fetch_preferences(w: &mut dyn World) -> Result<(), Failure> {
    let synced = w.me().identity(IdentityCommand::FetchPreferences)?;
    let (preferences, layout) = want!(
        synced,
        IdentityReply::Synced { preferences, layout } => (preferences, layout)
    );
    same!(
        (preferences.version, layout.version),
        (0, 0),
        "a new person's preferences and layout, never changed"
    );
    Ok(())
}

/// A change to the preferences that sets `set`.
fn change_preferences(set: wire::Preferences) -> IdentityCommand {
    IdentityCommand::UpdatePreferences(PreferencesPatch {
        set: Preferences(set),
        reset_keybindings: Vec::new(),
        reset_text_size: false,
    })
}

fn update_preferences(w: &mut dyn World) -> Result<(), Failure> {
    let calm = || {
        change_preferences(wire::Preferences {
            reduce_motion: Some(true),
            ..wire::Preferences::default()
        })
    };
    let now = want!(w.me().identity(calm())?, IdentityReply::Preferences(p) => p);
    same!(
        (now.reduce_motion, now.version),
        (Some(true), 1),
        "reduce motion"
    );
    let again = want!(w.me().identity(calm())?, IdentityReply::Preferences(p) => p);
    same!(again.version, 1, "the same change again changes nothing");
    let huge = change_preferences(wire::Preferences {
        text_size_percent: Some(200),
        ..wire::Preferences::default()
    });
    w.me()
        .refused(huge, ErrorCode::Invalid, wire::BAD_TEXT_SIZE)?;
    // The person's other sessions hear it; this one has its answer.
    w.me().expect_quiet("preferences_updated", |p| {
        matches!(p, Push::PreferencesUpdated(_))
    })
}

fn update_profile(w: &mut dyn World) -> Result<(), Failure> {
    let rename = ProfilePatch(profiles::UpdateProfile {
        display_name: Some("Ada Conform".into()),
        ..profiles::UpdateProfile::default()
    });
    let me = want!(
        w.me().identity(IdentityCommand::UpdateProfile(rename))?,
        IdentityReply::Profile(p) => p
    );
    same!(
        (me.id, me.display_name.as_str()),
        (w.my_id(), "Ada Conform"),
        "renamed"
    );
    w.me().refused(
        IdentityCommand::UpdateProfile(ProfilePatch::default()),
        ErrorCode::Invalid,
        profiles::NOTHING_TO_CHANGE,
    )
}

fn set_status(w: &mut dyn World) -> Result<(), Failure> {
    let busy = CustomStatus {
        emoji: "🎧".into(),
        text: "Heads down".into(),
        expires_at_ms: None,
    };
    let me = want!(
        w.me().identity(IdentityCommand::SetStatus(busy.clone()))?,
        IdentityReply::Profile(p) => p
    );
    same!(me.status, Some(busy.clone()), "status set");
    let long = CustomStatus {
        text: "x".repeat(status::STATUS_TEXT_MAX + 1),
        ..busy
    };
    w.me().refused(
        IdentityCommand::SetStatus(long),
        ErrorCode::Invalid,
        status::STATUS_TOO_LONG,
    )?;
    let cleared = want!(
        w.me().identity(IdentityCommand::SetStatus(CustomStatus::default()))?,
        IdentityReply::Profile(p) => p
    );
    same!(
        cleared.status,
        None::<CustomStatus>,
        "no emoji and no text clears it"
    );
    Ok(())
}

/// A change to the layout that sets the sidebar's width.
fn sidebar(width: u32) -> IdentityCommand {
    IdentityCommand::UpdateLayout(LayoutPatch(wire::UpdateLayout {
        set: Some(wire::LayoutState {
            sidebar_width: Some(width),
            ..wire::LayoutState::default()
        }),
        ..wire::UpdateLayout::default()
    }))
}

fn update_layout(w: &mut dyn World) -> Result<(), Failure> {
    let width = wire::SIDEBAR_MIN + 10;
    let now = want!(w.me().identity(sidebar(width))?, IdentityReply::Layout(l) => l);
    same!(
        (now.sidebar_width, now.version),
        (Some(width), 1),
        "the sidebar wider"
    );
    let again = want!(w.me().identity(sidebar(width))?, IdentityReply::Layout(l) => l);
    same!(again.version, 1, "the same change again changes nothing");
    w.me().refused(
        sidebar(wire::SIDEBAR_MAX + 1),
        ErrorCode::Invalid,
        wire::BAD_WIDTH,
    )?;
    w.me()
        .expect_quiet("layout_updated", |p| matches!(p, Push::LayoutUpdated(_)))
}

fn set_presence(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let dnd = PresenceChange {
        state: Some(PresenceState::Dnd),
        ..PresenceChange::default()
    };
    let now = want!(
        w.me().identity(IdentityCommand::SetPresence(dnd))?,
        IdentityReply::Presence(p) => p
    );
    same!(
        (now.person, now.state, now.invisible),
        (me, PresenceState::Dnd, false),
        "do not disturb"
    );
    let offline = PresenceChange {
        state: Some(PresenceState::Offline),
        ..PresenceChange::default()
    };
    w.me().refused(
        IdentityCommand::SetPresence(offline),
        ErrorCode::Invalid,
        presence::NOT_A_CHOICE,
    )?;
    let hidden = PresenceChange {
        invisible: Some(true),
        ..PresenceChange::default()
    };
    let now = want!(
        w.me().identity(IdentityCommand::SetPresence(hidden))?,
        IdentityReply::Presence(p) => p
    );
    same!(
        (now.state, now.invisible),
        (PresenceState::Dnd, true),
        "invisible, still do not disturb underneath"
    );
    // Only watchers hear presence; this connection watches nobody.
    w.me().expect_quiet(
        "presence_changed about the person",
        |p| matches!(p, Push::PresenceChanged(p) if p.person == me),
    )
}

fn subscribe_presence(w: &mut dyn World) -> Result<(), Failure> {
    let (_, co) = with_member(w, WorkspaceKind::Team)?;
    let stranger = w.stranger()?;
    let me = w.my_id();
    let asked = vec![stranger.id, co.id, me, unknown()];
    let now = want!(
        w.me().identity(IdentityCommand::SubscribePresence { people: asked })?,
        IdentityReply::Presences(p) => p
    );
    let mut seen = vec![me, co.id];
    if w.has(Gap::StrangersShow) {
        seen.push(stranger.id);
    }
    same!(
        now.iter().map(|p| p.person).collect::<Vec<_>>(),
        sorted(seen),
        "the people the person may see, by id"
    );
    let mine = now
        .iter()
        .find(|p| p.person == me)
        .ok_or_else(|| Failure::new("no presence of the person's own"))?;
    same!(
        (mine.state, mine.invisible),
        (PresenceState::Online, false),
        "the person, connected"
    );
    let too_many: Vec<PersonId> = (1..=presence::WATCH_MAX + 1).map(numbered).collect();
    w.me().refused(
        IdentityCommand::SubscribePresence { people: too_many },
        ErrorCode::Invalid,
        presence::TOO_MANY_PEOPLE,
    )
}

fn search_people(w: &mut dyn World) -> Result<(), Failure> {
    let stranger = w.stranger()?;
    let me = w.my_id();
    let search = |workspace| IdentityCommand::SearchPeople {
        query: stranger.find.clone(),
        workspace,
        limit: 0,
    };
    let found = want!(w.me().identity(search(None))?, IdentityReply::People(p) => p);
    let hit = found
        .iter()
        .find(|f| f.profile.id == stranger.id)
        .ok_or_else(|| Failure::new(format!("{} not found: {found:?}", stranger.find)))?;
    same!(
        (hit.member, hit.invited),
        (false, false),
        "no workspace asked about"
    );
    ensure!(
        found.iter().all(|f| f.profile.id != me),
        "the person found themselves: {found:?}"
    );
    w.me().refused(
        IdentityCommand::SearchPeople {
            query: "a".into(),
            workspace: None,
            limit: 0,
        },
        ErrorCode::Invalid,
        people::BAD_QUERY,
    )?;
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let found = want!(
        w.me().identity(search(Some(team.id)))?,
        IdentityReply::People(p) => p
    );
    let hit = found
        .iter()
        .find(|f| f.profile.id == stranger.id)
        .ok_or_else(|| Failure::new(format!("{} not found: {found:?}", stranger.find)))?;
    same!(
        (hit.member, hit.invited),
        (false, false),
        "neither in the person's team nor invited"
    );
    Ok(())
}
