//! Settings → Profile (G25), headless: the page asks for your profile again on open, fills its fields, matches its snapshot, and Save sends only what changed; "Saved"
//! shows once the server keeps it. An empty name is refused beside the field before anything
//! goes; a change the server refuses says why beside Save. The time zone is chosen from the
//! select. A chosen picture is made on this device and uploaded (a bar says how far); Remove
//! picture clears it and is heard (the app's live region).

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::profiles::NAME_EMPTY;
use kizuna_client_core::backend::{MediaCommand, Profile, ProfilePatch};
use kizuna_client_view::settings::{words, zones};
use kizuna_feature_settings::Page;
use kizuna_session::{
    ApiError, BackendError, Command, ErrorCode, Event, IdentityCommand, IdentityReply, Reply,
};
use settings_support::{answer, labelled, me, open_at, page_outline, press, tab_to};
use support::world::shell_window;
use support::{NOW_MS, TestServer, activate, baseline, find, snapshot};

fn ada() -> Profile {
    let mut ada = Profile::new(me(), "ada", "Ada Lovelace");
    ada.pronouns = "she/her".into();
    ada.title = "Analyst".into();
    ada
}

fn fetch_me(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::FetchProfiles { ids }) if ids == &[me()])
}

fn update(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::UpdateProfile(_)))
}

/// The profile update last sent.
fn patch_sent(server: &TestServer) -> Option<ProfilePatch> {
    match server.command(server.sent(update)?) {
        Some(Command::Identity(IdentityCommand::UpdateProfile(patch))) => Some(patch),
        _ => None,
    }
}

/// Replaces what the field named `name` holds with `text`.
fn retype(name: &str, text: &str, cx: &mut VisualTestContext) {
    tab_to("TextInput", name, cx);
    cx.simulate_keystrokes("secondary-a backspace");
    if !text.is_empty() {
        cx.simulate_input(text);
    }
    cx.run_until_parked();
}

#[gpui::test]
fn the_profile_fills_and_saves_only_what_changed(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Profile, cx);
    let reply = Reply::Identity(IdentityReply::Profiles(vec![ada()]));
    answer(&server, &session, fetch_me, reply, cx);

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
    answer(
        &server,
        &session,
        update,
        IdentityReply::Profile(kept).into(),
        cx,
    );
    assert!(labelled(&snapshot(cx), |l| l == words::SAVED));
}

#[gpui::test]
fn an_empty_name_and_a_refusal_are_said_beside_them(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Profile, cx);
    let reply = Reply::Identity(IdentityReply::Profiles(vec![ada()]));
    answer(&server, &session, fetch_me, reply, cx);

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
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Profile, cx);
    let reply = Reply::Identity(IdentityReply::Profiles(vec![ada()]));
    answer(&server, &session, fetch_me, reply, cx);

    let name = format!("{}: {}", words::TIME_ZONE, words::ZONE_NOT_SET);
    tab_to("ComboBox", &name, cx);
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    activate(cx, "enter");
    let device = kizuna_desktop::calendar::device_zone_name();
    let options = zones::options("", &device, |n| {
        kizuna_desktop::calendar::offset_in(n, NOW_MS)
    });
    let last = options.last().unwrap().name.clone();
    press(words::SAVE, cx);
    assert_eq!(
        patch_sent(&server),
        Some(ProfilePatch::about(None, None, None, Some(last)))
    );
}

#[gpui::test]
fn a_picture_is_made_here_and_uploaded_then_removed(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Profile, cx);
    let reply = Reply::Identity(IdentityReply::Profiles(vec![ada()]));
    answer(&server, &session, fetch_me, reply, cx);

    let chosen = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../deploy/desktop/icons/dev/linux-128.png");
    assert!(
        chosen.exists(),
        "the test picture is at {}",
        chosen.display()
    );
    press(words::UPLOAD_PICTURE, cx);
    cx.simulate_path_prompt_response(|_| Some(vec![chosen.clone()]));
    cx.run_until_parked();
    assert!(
        server
            .sent(|c| matches!(c, Command::Media(MediaCommand::BeginPicture(_))))
            .is_some(),
        "the picture's upload began"
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l == words::PICTURE_UPLOADING),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_some(),
        "{outline}"
    );
}

#[gpui::test]
fn remove_picture_clears_it_and_is_heard(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_at(&view, Page::Profile, cx);
    let mut with = ada();
    with.avatar = Some(support::world::id("avatar"));
    let reply = Reply::Identity(IdentityReply::Profiles(vec![with]));
    answer(&server, &session, fetch_me, reply, cx);
    assert!(labelled(&snapshot(cx), |l| l == words::PICTURE_SET));

    press(words::REMOVE_PICTURE, cx);
    assert_eq!(patch_sent(&server), Some(ProfilePatch::picture(None)));
    answer(
        &server,
        &session,
        update,
        IdentityReply::Profile(ada()).into(),
        cx,
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Status", |l| l == words::PICTURE_REMOVED).is_some(),
        "{outline}"
    );
    assert!(
        labelled(&tree, |l| l == words::PICTURE_INITIALS),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_none(),
        "{outline}"
    );
}
