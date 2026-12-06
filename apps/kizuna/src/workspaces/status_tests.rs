//! Custom status (slice 8.4) against a real PostgreSQL, as the workspace
//! tests, with an in-memory KEK for OpenBao Transit.

use kizuna_contract_identity::profiles::{Profile, UpdateProfile};
use kizuna_contract_identity::status::{
    BAD_STATUS_EXPIRY, CustomStatus, STATUS_TOO_LONG, SetStatus,
};
use uuid::Uuid;

use super::super::files::tests::Team;
use super::super::messages::bytes;
use super::super::{Error, Workspaces};
use super::{STATUS_CANT_SAVE, now_ms};

const HOUR_MS: i64 = 60 * 60 * 1000;

async fn set(
    w: &Workspaces,
    who: Uuid,
    emoji: &str,
    text: &str,
    at: i64,
) -> Result<Profile, Error> {
    w.set_status(
        who,
        &SetStatus {
            emoji: emoji.into(),
            text: text.into(),
            expires_at_ms: at,
        },
    )
    .await
}

/// `whose` profile as `who` sees it.
async fn seen(t: &Team, who: Uuid, whose: Uuid) -> Profile {
    let mut found = t.w.fetch_profiles(who, &[bytes(whose)]).await.unwrap();
    found.profiles.pop().unwrap()
}

/// Ada sets a status: her reply and Bo's view carry it, the text sealed at
/// rest; a profile edit keeps it; it clears itself when its time passes,
/// and an empty one clears it at once.
#[tokio::test]
async fn a_status_is_seen_until_it_clears() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let later = now_ms() + HOUR_MS;
    let now = set(&t.w, t.ada, " 🌴 ", " On holiday ", later)
        .await
        .unwrap();
    let holiday = CustomStatus {
        emoji: "🌴".into(),
        text: "On holiday".into(),
        expires_at_ms: later,
    };
    assert_eq!(now.status.as_ref(), Some(&holiday));
    // Milliseconds round-trip through the database's microseconds.
    assert_eq!(seen(&t, t.bo, t.ada).await.status, Some(holiday.clone()));
    let at_rest: (Vec<u8>, Option<String>) = sqlx::query_as(
        "SELECT status_text_ct, status_emoji FROM identity.profiles WHERE principal_id = $1",
    )
    .bind(t.ada)
    .fetch_one(&t.world.pool)
    .await
    .unwrap();
    assert!(!at_rest.0.windows(7).any(|w| w == b"holiday"));
    assert_eq!(at_rest.1.as_deref(), Some("🌴"));

    let edited =
        t.w.update_profile(
            t.ada,
            &UpdateProfile {
                title: Some("Founder".into()),
                ..UpdateProfile::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(edited.status, Some(holiday));

    sqlx::query(
        "UPDATE identity.profiles SET status_expires_at = now() - interval '1 second'
         WHERE principal_id = $1",
    )
    .bind(t.ada)
    .execute(&t.world.pool)
    .await
    .unwrap();
    assert_eq!(seen(&t, t.bo, t.ada).await.status, None);

    // An emoji alone needs no key and may never clear.
    let busy = set(&t.w, t.bo, "📅", "", 0).await.unwrap().status.unwrap();
    assert_eq!((busy.text.as_str(), busy.expires_at_ms), ("", 0));
    assert_eq!(seen(&t, t.ada, t.bo).await.status, Some(busy));
    let cleared = set(&t.w, t.bo, "", "  ", 0).await.unwrap();
    assert_eq!(cleared.status, None);
    assert_eq!(seen(&t, t.ada, t.bo).await.status, None);
    t.world.finish().await;
}

/// A bad status changes nothing; without keys only the text is refused.
#[tokio::test]
async fn a_bad_status_is_refused() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let later = now_ms() + HOUR_MS;
    set(&t.w, t.ada, "🎧", "Focusing", later).await.unwrap();
    assert_eq!(
        set(&t.w, t.ada, "🌴", "Away", now_ms() - 1).await,
        Err(Error::Invalid(BAD_STATUS_EXPIRY.into()))
    );
    assert_eq!(
        set(&t.w, t.ada, "🌴", &"a".repeat(101), 0).await,
        Err(Error::Invalid(STATUS_TOO_LONG.into()))
    );
    assert_eq!(
        seen(&t, t.bo, t.ada).await.status.map(|s| s.text),
        Some("Focusing".into())
    );

    let keyless = t.w.clone().with_keys(None);
    assert!(matches!(
        set(&keyless, t.ada, "🌴", "Away", 0).await,
        Err(Error::Down(STATUS_CANT_SAVE, _))
    ));
    assert!(set(&keyless, t.ada, "🌴", "", 0).await.is_ok());
    // A text that can't be opened now is left out; the profile still shows.
    set(&t.w, t.ada, "🌴", "Away", 0).await.unwrap();
    let mut found = keyless.fetch_profiles(t.bo, &[bytes(t.ada)]).await.unwrap();
    let status = found.profiles.pop().unwrap().status.unwrap();
    assert_eq!((status.emoji.as_str(), status.text.as_str()), ("🌴", ""));
    t.world.finish().await;
}
