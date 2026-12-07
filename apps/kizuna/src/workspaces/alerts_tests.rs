//! Alerts (slice 13.2) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK standing in for OpenBao Transit.

use std::sync::Arc;

use kizuna_contract_conversation as conv;
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, mentions::user_token};
use kizuna_contract_readstate::{self as readstate, AlertKind as A};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, relay_all, service};
use super::super::{Posted, Workspaces};

async fn say(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> Posted {
    w.send_message(
        who,
        &messaging::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(messaging::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
}

fn alerted(p: &Posted) -> Vec<(Uuid, A)> {
    p.alerts.iter().map(|(who, a)| (*who, a.kind())).collect()
}

async fn mute(w: &Workspaces, who: Uuid, scope: readstate::ScopeKind, id: &[u8], muted: bool) {
    w.set_notification_prefs(
        who,
        &readstate::SetNotificationPrefs {
            prefs: vec![readstate::NotificationPref {
                scope_kind: scope.into(),
                scope_id: id.to_vec(),
                muted,
                muted_until_ms: 0,
            }],
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

/// A mention alerts whom it tells, with the text and seq; a DM alerts the
/// other person for every message (one alert when it mentions them too);
/// never the author; muting the channel or the workspace silences the
/// alert but not the inbox; a reaction alerts its author unless muted.
#[tokio::test]
async fn alerts_go_to_whom_it_is_for_unless_muted() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at_ada = user_token(ada.as_bytes());

    // A mention: Ada is alerted, with the message's text and seq.
    let text = format!("{at_ada} ready?");
    let posted = say(&w, bo, &general, &text).await;
    assert_eq!(alerted(&posted), [(ada, A::Mention)]);
    let alert = &posted.alerts[0].1;
    assert_eq!(
        (alert.text.as_str(), alert.seq, alert.actor_id.clone()),
        (text.as_str(), posted.message.seq, bytes(bo))
    );
    assert_eq!(alert.notification_id, posted.told[0].1.id);
    // A plain message in a channel: nobody.
    assert!(say(&w, bo, &general, "lunch").await.alerts.is_empty());

    // Muted, the channel: told in the inbox, not alerted.
    mute(&w, ada, readstate::ScopeKind::Channel, &general, true).await;
    let quiet = say(&w, bo, &general, &format!("{at_ada} again")).await;
    assert_eq!((quiet.told.len(), quiet.alerts.len()), (1, 0));
    mute(&w, ada, readstate::ScopeKind::Channel, &general, false).await;
    mute(&w, ada, readstate::ScopeKind::Workspace, &made.id, true).await;
    assert!(
        say(&w, bo, &general, &format!("{at_ada} hm"))
            .await
            .alerts
            .is_empty()
    );
    mute(&w, ada, readstate::ScopeKind::Workspace, &made.id, false).await;

    // A DM: every message alerts the other person, once even with a
    // mention; never its author.
    let dm = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(ada)],
            },
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let hi = say(&w, bo, &dm.channel_id, "hi").await;
    assert_eq!(alerted(&hi), [(ada, A::DirectMessage)]);
    assert!(hi.alerts[0].1.notification_id.is_empty());
    assert_eq!(
        alerted(&say(&w, bo, &dm.channel_id, &format!("{at_ada} hi")).await),
        [(ada, A::Mention)]
    );
    assert_eq!(
        alerted(&say(&w, ada, &dm.channel_id, "hey").await),
        [(bo, A::DirectMessage)]
    );

    // A reaction to Ada's message: alerted unless she muted the channel.
    let hers = say(&w, ada, &general, "Ship it?").await;
    let react = |emoji: &str| messaging::AddReaction {
        channel_id: general.clone(),
        message_id: hers.message.id.clone(),
        emoji: emoji.into(),
    };
    let (_, changed) = w.add_reaction(bo, &react("🎉")).await.unwrap();
    assert!(changed.unwrap().alert);
    mute(&w, ada, readstate::ScopeKind::Channel, &general, true).await;
    let (_, changed) = w.add_reaction(bo, &react("👀")).await.unwrap();
    let changed = changed.unwrap();
    assert!(changed.told.is_some() && !changed.alert);
    world.finish().await;
}

fn level(
    scope: readstate::ScopeKind,
    id: &[u8],
    level: readstate::NotifyLevel,
) -> readstate::LevelPref {
    readstate::LevelPref {
        scope_kind: scope.into(),
        scope_id: id.to_vec(),
        level: level.into(),
    }
}

async fn everything(w: &Workspaces, here: &[Uuid], p: &Posted) -> Vec<(Uuid, A)> {
    let got = w.everything_alerts(p, here).await;
    got.iter().map(|(who, a)| (*who, a.kind())).collect()
}

async fn set(
    w: &Workspaces,
    who: Uuid,
    levels: Vec<readstate::LevelPref>,
    dnd_schedule: Option<readstate::DndSchedule>,
) -> Result<readstate::NotificationPrefs, super::super::Error> {
    w.set_notification_prefs(
        who,
        &readstate::SetNotificationPrefs {
            prefs: Vec::new(),
            levels,
            dnd_schedule,
            ..Default::default()
        },
    )
    .await
}

fn always(enabled: bool, timezone: &str) -> readstate::DndSchedule {
    readstate::DndSchedule {
        enabled,
        from_minute: 0,
        to_minute: 0,
        days: readstate::ALL_DAYS,
        urgent_bypass: false,
        timezone: timezone.into(),
    }
}

/// Levels (13.3): at all, every plain message in a workspace channel
/// alerts (never its author, nor in a DM); a channel's level over its
/// workspace's over the global one; at nothing, or inside the schedule, a
/// mention is told but not alerted, and a reaction neither. The schedule
/// keeps the person's time zone (UTC without one) and refuses one the
/// database doesn't know.
#[tokio::test]
async fn levels_and_the_schedule_decide_alerts() {
    use readstate::{NotifyLevel as L, ScopeKind as S};
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let (ada, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    join(&w, &access, &made, &[bo, cy]).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at_ada = user_token(ada.as_bytes());
    let here = [ada, bo, cy];

    // The default: a plain message alerts nobody.
    assert!(
        everything(&w, &here, &say(&w, bo, &general, "lunch").await)
            .await
            .is_empty()
    );
    // All, everywhere: Ada hears every plain message but her own.
    let kept = set(&w, ada, vec![level(S::Global, &[], L::All)], None)
        .await
        .unwrap();
    assert_eq!(kept.levels[0].level(), L::All);
    let plain = say(&w, bo, &general, "lunch?").await;
    assert_eq!(everything(&w, &here, &plain).await, [(ada, A::Message)]);
    let alert = &w.everything_alerts(&plain, &here).await[0].1;
    assert_eq!(
        (alert.text.as_str(), alert.seq, alert.workspace_id.clone()),
        ("lunch?", plain.message.seq, made.id.clone())
    );
    assert!(
        everything(&w, &here, &say(&w, ada, &general, "mine").await)
            .await
            .is_empty()
    );
    // A mention to her at all: the mention's alert only, not a second.
    let mention = say(&w, bo, &general, &format!("{at_ada} hi")).await;
    assert_eq!(alerted(&mention), [(ada, A::Mention)]);
    assert!(everything(&w, &here, &mention).await.is_empty());

    // The channel at mentions over the global all: plain messages quiet.
    set(
        &w,
        ada,
        vec![level(S::Channel, &general, L::Mentions)],
        None,
    )
    .await
    .unwrap();
    assert!(
        everything(&w, &here, &say(&w, bo, &general, "tea").await)
            .await
            .is_empty()
    );
    // The workspace at nothing, the channel back to its default: a
    // mention is told, not alerted; a reaction to her neither.
    set(
        &w,
        ada,
        vec![
            level(S::Workspace, &made.id, L::Nothing),
            level(S::Channel, &general, L::Default),
        ],
        None,
    )
    .await
    .unwrap();
    let quiet = say(&w, bo, &general, &format!("{at_ada} there?")).await;
    assert_eq!((quiet.told.len(), quiet.alerts.len()), (1, 0));
    let hers = say(&w, ada, &general, "Ship it?").await;
    let (_, changed) = w
        .add_reaction(
            bo,
            &messaging::AddReaction {
                channel_id: general.clone(),
                message_id: hers.message.id.clone(),
                emoji: "🎉".into(),
            },
        )
        .await
        .unwrap();
    assert!(!changed.unwrap().alert);
    set(
        &w,
        ada,
        vec![level(S::Workspace, &made.id, L::Default)],
        None,
    )
    .await
    .unwrap();
    let fetched = w.fetch_notification_prefs(ada).await.unwrap();
    assert_eq!(fetched.levels, [level(S::Global, &[], L::All)]);

    // Inside her schedule (all day, every day; her time zone: UTC without
    // one): a mention is told, not alerted, nor a plain message.
    let kept = set(&w, ada, Vec::new(), Some(always(true, "")))
        .await
        .unwrap();
    assert_eq!(kept.dnd_schedule.unwrap().timezone, "UTC");
    let quiet = say(&w, bo, &general, &format!("{at_ada} now?")).await;
    assert_eq!((quiet.told.len(), quiet.alerts.len()), (1, 0));
    assert!(everything(&w, &here, &quiet).await.is_empty());
    assert!(
        everything(&w, &here, &say(&w, bo, &general, "x").await)
            .await
            .is_empty()
    );
    // Off: alerted again.
    set(&w, ada, Vec::new(), Some(always(false, "Asia/Tokyo")))
        .await
        .unwrap();
    let loud = say(&w, bo, &general, &format!("{at_ada} now!")).await;
    assert_eq!(alerted(&loud), [(ada, A::Mention)]);
    let fetched = w.fetch_notification_prefs(ada).await.unwrap();
    let schedule = fetched.dnd_schedule.unwrap();
    assert!(!schedule.enabled && schedule.timezone == "Asia/Tokyo");
    // A time zone the database doesn't know: refused, nothing changed.
    let refused = set(
        &w,
        ada,
        vec![level(S::Global, &[], L::Nothing)],
        Some(always(true, "Mars/Olympus_Mons")),
    )
    .await;
    assert!(matches!(refused, Err(super::super::Error::Invalid(_))));
    let fetched = w.fetch_notification_prefs(ada).await.unwrap();
    assert_eq!(fetched.levels, [level(S::Global, &[], L::All)]);
    assert!(!fetched.dnd_schedule.unwrap().enabled);
    // A level for a channel she can't see: refused.
    let elsewhere = Uuid::now_v7();
    assert!(matches!(
        set(
            &w,
            ada,
            vec![level(S::Channel, elsewhere.as_bytes(), L::All)],
            None
        )
        .await,
        Err(super::super::Error::Forbidden(_))
    ));

    // A DM: its own alerts only, never "every message" ones.
    let dm = w
        .open_dm(
            bo,
            &conv::OpenDm {
                principal_ids: vec![bytes(ada)],
            },
        )
        .await
        .unwrap();
    relay_all(&access).await;
    let hi = say(&w, bo, &dm.channel_id, "hi").await;
    assert_eq!(alerted(&hi), [(ada, A::DirectMessage)]);
    assert!(everything(&w, &here, &hi).await.is_empty());
    world.finish().await;
}
