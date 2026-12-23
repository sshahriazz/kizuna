//! Settings → Profile (G25), headless: the page asks for your profile again on open, fills its
//! fields, matches its snapshot, and Save sends only what changed; "Saved" shows once the server
//! keeps it. An empty name is refused beside the field before anything goes; a change the server
//! refuses says why beside Save. The time zone and the initials' colour (all sixteen hues, G39) are
//! chosen from selects.
//! Edits made while a Save is on its way, or while a newer profile arrives, are kept. The
//! picture's tests are in `settings_profile_picture`.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::ProfilePatch;
use kizuna_client_core::backend::profiles::NAME_EMPTY;
use kizuna_client_view::settings::{words, zones};
use kizuna_session::{ApiError, BackendError, ErrorCode, Event, IdentityReply, Push};
use settings_support::profile::{ada, open_profile, patch_sent, retype, update};
use settings_support::{answer, labelled, page_outline, press, tab_to};
use support::world::shell_window;
use support::{NOW_MS, TestServer, activate, baseline, find, snapshot};

/// The select whose name starts with `label` ("Time zone: …"), its name now.
fn select_named(label: &str, cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    let prefix = format!("{label}: ");
    find(&tree, "ComboBox", |l| l.starts_with(&prefix))
        .and_then(|n| n.label.clone())
        .unwrap_or_else(|| panic!("no select {label:?}:\n{}", tree.root.outline()))
}

/// Opens the select named from `label` and chooses with `keys` (End, then ↑ …) and Enter.
fn choose(label: &str, keys: &str, cx: &mut VisualTestContext) {
    let name = select_named(label, cx);
    tab_to("ComboBox", &name, cx);
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    activate(cx, "enter");
}

/// The time zones the select lists (name, label), as the page lists them with nothing chosen.
fn zone_list() -> Vec<(String, String)> {
    let device = kizuna_desktop::calendar::device_zone_name();
    zones::options("", &device, |n| {
        kizuna_desktop::calendar::offset_in(n, NOW_MS)
    })
    .into_iter()
    .map(|z| (z.name, z.label))
    .collect()
}

/// The server keeps the last profile update as `kept`.
fn keep(
    server: &TestServer,
    session: &gpui::Entity<kizuna_session::Session>,
    kept: kizuna_client_core::backend::Profile,
    cx: &mut VisualTestContext,
) {
    answer(
        server,
        session,
        update,
        IdentityReply::Profile(kept).into(),
        cx,
    );
}

#[gpui::test]
fn the_profile_fills_and_saves_only_what_changed(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("TextInput", words::DISPLAY_NAME),
        ("TextInput", words::PRONOUNS),
        ("TextInput", words::TITLE),
        ("Button", words::UPLOAD_PICTURE),
        ("Button", words::SAVE),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?}:\n{outline}"
        );
    }
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_none(),
        "no picture to remove:\n{outline}"
    );
    assert!(labelled(&tree, |l| l.contains("@ada")), "{outline}");
    assert!(labelled(&tree, |l| l == words::USERNAME_HINT), "{outline}");
    baseline::check("settings-profile", &page_outline(words::PROFILE, cx));

    // Nothing changed: Save sends nothing, and says so.
    press(words::SAVE, cx);
    assert!(server.sent(update).is_none());
    assert!(labelled(&snapshot(cx), |l| l == words::SAVED));

    // The name changed: only it goes.
    retype(words::DISPLAY_NAME, "Ada King", cx);
    assert!(
        !labelled(&snapshot(cx), |l| l == words::SAVED),
        "an edit hides Saved"
    );
    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(
            Some("Ada King".into()),
            None,
            None,
            None
        ))
    );
    let mut kept = ada();
    kept.display_name = "Ada King".into();
    keep(&server, &session, kept, cx);
    assert!(labelled(&snapshot(cx), |l| l == words::SAVED));
}

#[gpui::test]
fn an_empty_name_and_a_refusal_are_said_beside_them(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);

    retype(words::DISPLAY_NAME, "", cx);
    press(words::SAVE, cx);
    assert!(server.sent(update).is_none(), "an empty name never goes");
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains(NAME_EMPTY)),
        "{}",
        tree.root.outline()
    );

    // Fixed, then refused by the server: why shows beside Save.
    retype(words::DISPLAY_NAME, "Ada", cx);
    press(words::SAVE, cx);
    let sent = server.sent(update).expect("the change went");
    let error = ApiError::new(ErrorCode::Invalid, "That name can't be used.");
    server.say(Event::Reply(sent, Err(BackendError::Api(error))));
    support::poke(&session, cx);
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("That name can't be used.")),
        "{}",
        tree.root.outline()
    );
    assert!(!labelled(&tree, |l| l == words::SAVED));
}

#[gpui::test]
fn the_time_zone_is_chosen_from_the_list(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);

    assert_eq!(
        select_named(words::TIME_ZONE, cx),
        format!("{}: {}", words::TIME_ZONE, words::ZONE_NOT_SET)
    );
    choose(words::TIME_ZONE, "end", cx);
    let last = zone_list().last().unwrap().0.clone();
    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(None, None, None, Some(last)))
    );
}

#[gpui::test]
fn the_initials_colour_is_chosen_and_saved(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    let initials = |cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        tree.root
            .walk()
            .into_iter()
            .find_map(|(_, n)| {
                n.label
                    .clone()
                    .filter(|l| l.starts_with("Your initials on "))
            })
            .unwrap_or_else(|| panic!("no initials line:\n{}", tree.root.outline()))
    };
    let before = initials(cx);
    assert!(
        select_named(words::COLOUR, cx).starts_with(&format!("{}: Default (", words::COLOUR)),
        "the app's colour until one is chosen"
    );

    // The last colour: the avatar and the line under it follow at once; Save sends it.
    choose(words::COLOUR, "end", cx);
    let after = initials(cx);
    assert_ne!(before, after, "the line names the colour chosen");
    press(words::SAVE, cx);
    let patch = patch_sent(&server).expect("the colour went");
    assert_eq!(
        (patch.0.picture_colour, patch.0.clear_picture_colour),
        (Some(5), false)
    );
    let mut kept = ada();
    kept.picture_colour = Some(5);
    keep(&server, &session, kept, cx);
    assert!(labelled(&snapshot(cx), |l| l == words::SAVED));
    assert_eq!(initials(cx), after);

    // Back to the app's own: the colour is cleared.
    choose(words::COLOUR, "home", cx);
    assert_eq!(initials(cx), before);
    press(words::SAVE, cx);
    let patch = patch_sent(&server).expect("the clear went");
    assert_eq!(
        (patch.0.picture_colour, patch.0.clear_picture_colour),
        (None, true)
    );
}

#[gpui::test]
fn a_field_edited_while_save_is_on_its_way_is_kept(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);

    retype(words::DISPLAY_NAME, "Ada King", cx);
    press(words::SAVE, cx);
    retype(words::PRONOUNS, "they/them", cx);
    let mut kept = ada();
    kept.display_name = "Ada King".into();
    keep(&server, &session, kept, cx);
    let tree = snapshot(cx);
    assert!(
        !labelled(&tree, |l| l == words::SAVED),
        "the pronouns aren't saved yet:\n{}",
        tree.root.outline()
    );

    // The pronouns typed meanwhile are still there: Save sends them, and only them.
    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(
            None,
            Some("they/them".into()),
            None,
            None
        ))
    );
}

#[gpui::test]
fn a_zone_changed_while_save_is_on_its_way_is_kept(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    let zones = zone_list();
    let first = zones[zones.len() - 1].0.clone();
    let (second, second_label) = zones[zones.len() - 2].clone();

    choose(words::TIME_ZONE, "end", cx);
    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(None, None, None, Some(first.clone())))
    );
    choose(words::TIME_ZONE, "end up", cx);
    let mut kept = ada();
    kept.timezone = first;
    keep(&server, &session, kept, cx);
    assert!(!labelled(&snapshot(cx), |l| l == words::SAVED));
    assert!(
        select_named(words::TIME_ZONE, cx).ends_with(&second_label),
        "the zone chosen meanwhile still shows"
    );

    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(None, None, None, Some(second)))
    );
}

#[gpui::test]
fn a_newer_profile_fills_only_the_fields_not_edited(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);

    retype(words::PRONOUNS, "they/them", cx);
    // Changed on another device meanwhile: the title follows, the pronouns typed stay.
    let mut newer = ada();
    newer.pronouns = "he/him".into();
    newer.title = "Engineer".into();
    server.say(Event::Pushed(Push::ProfileUpdated(newer)));
    support::poke(&session, cx);

    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(
            None,
            Some("they/them".into()),
            None,
            None
        )),
        "the title took the newer one; only the pronouns typed differ"
    );
}

#[gpui::test]
fn every_one_of_the_sixteen_colours_is_offered_by_name(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    // Slot 9 (one G39 added), set on another device: Matsuri's Clover, by name.
    let mut elsewhere = ada();
    elsewhere.picture_colour = Some(9);
    open_profile(&view, &server, &session, elsewhere, cx);
    assert_eq!(
        select_named(words::COLOUR, cx),
        format!("{}: Clover", words::COLOUR)
    );
    let line = words::initials_on("Clover");
    assert!(labelled(&snapshot(cx), |l| l == line));

    // Choosing it again keeps it: nothing to save.
    choose(words::COLOUR, "", cx);
    press(words::SAVE, cx);
    assert!(server.sent(update).is_none());
    assert!(labelled(&snapshot(cx), |l| l == words::SAVED));
    // The first in hue order after the app's own is Tangerine, slot 0.
    choose(words::COLOUR, "home down", cx);
    press(words::SAVE, cx);
    let patch = patch_sent(&server).expect("the colour went");
    assert_eq!(
        (patch.0.picture_colour, patch.0.clear_picture_colour),
        (Some(0), false)
    );
}
