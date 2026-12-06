//! Profile editing (slice 3.4) against a real PostgreSQL, as the
//! workspace tests.

use kizuna_contract_identity::profiles as contract;
use uuid::Uuid;

use super::super::Error;
use super::super::files::tests::Team;
use super::super::messages::bytes;

/// Ada changes her profile: each field set is kept, the rest stay; an
/// empty field is removed; Bo reads it as it is now. The username stays
/// as chosen. A bad field changes nothing.
#[tokio::test]
async fn a_profile_changes_field_by_field() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let w = &t.w;
    let now = w
        .update_profile(
            t.ada,
            &contract::UpdateProfile {
                display_name: Some(" Ada Okafor ".into()),
                pronouns: Some("she/her".into()),
                title: Some("Founder".into()),
                timezone: Some("Africa/Lagos".into()),
                picture_colour: Some(3),
                ..contract::UpdateProfile::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            now.display_name.as_str(),
            now.pronouns.as_str(),
            now.title.as_str(),
            now.timezone.as_str(),
            now.picture_colour
        ),
        ("Ada Okafor", "she/her", "Founder", "Africa/Lagos", Some(3))
    );
    let username = now.username.clone();

    // Only the title goes, and the colour back to the app's own.
    let later = w
        .update_profile(
            t.ada,
            &contract::UpdateProfile {
                title: Some(String::new()),
                clear_picture_colour: true,
                ..contract::UpdateProfile::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            later.title.as_str(),
            later.picture_colour,
            later.pronouns.as_str()
        ),
        ("", None, "she/her")
    );
    assert_eq!(later.username, username, "the username stays");
    let seen = w.fetch_profiles(t.bo, &[bytes(t.ada)]).await.unwrap();
    assert_eq!(seen.profiles, vec![later.clone()]);

    // Refused, and nothing changes.
    for bad in [
        contract::UpdateProfile::default(),
        contract::UpdateProfile {
            display_name: Some(" ".into()),
            ..contract::UpdateProfile::default()
        },
        contract::UpdateProfile {
            timezone: Some("Lagos".into()),
            pronouns: Some("they/them".into()),
            ..contract::UpdateProfile::default()
        },
    ] {
        assert!(matches!(
            w.update_profile(t.ada, &bad).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(
        w.fetch_profiles(t.ada, &[bytes(t.ada)])
            .await
            .unwrap()
            .profiles,
        vec![later]
    );
    // Nobody: not found.
    assert!(matches!(
        w.update_profile(
            Uuid::now_v7(),
            &contract::UpdateProfile {
                title: Some("x".into()),
                ..contract::UpdateProfile::default()
            }
        )
        .await,
        Err(Error::NotFound(_))
    ));
    t.world.finish().await;
}
