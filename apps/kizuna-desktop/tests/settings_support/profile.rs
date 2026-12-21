//! What the Profile page's tests share: Ada's profile, the page open with it, the commands it
//! sends, and retyping a field.

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::{Profile, ProfilePatch};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_settings::{Page, SettingsScreen};
use kizuna_session::{Command, IdentityCommand, IdentityReply, Reply, Session};

use super::{answer, me, open_at, tab_to};
use crate::support::TestServer;

/// Ada as the server keeps her.
pub fn ada() -> Profile {
    let mut ada = Profile::new(me(), "ada", "Ada Lovelace");
    ada.pronouns = "she/her".into();
    ada.title = "Analyst".into();
    ada
}

/// The page asking for your profile again.
pub fn fetch_me(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::FetchProfiles { ids }) if ids == &[me()])
}

/// A profile update.
pub fn update(c: &Command) -> bool {
    matches!(c, Command::Identity(IdentityCommand::UpdateProfile(_)))
}

/// The profile update last sent.
pub fn patch_sent(server: &TestServer) -> Option<ProfilePatch> {
    match server.command(server.sent(update)?) {
        Some(Command::Identity(IdentityCommand::UpdateProfile(patch))) => Some(patch),
        _ => None,
    }
}

/// Settings open at Profile, wide, with `profile` as the server answers the page's ask.
pub fn open_profile(
    view: &Entity<AppView>,
    server: &TestServer,
    session: &Entity<Session>,
    profile: Profile,
    cx: &mut VisualTestContext,
) -> Entity<SettingsScreen> {
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let screen = open_at(view, Page::Profile, cx);
    let reply = Reply::Identity(IdentityReply::Profiles(vec![profile]));
    answer(server, session, fetch_me, reply, cx);
    screen
}

/// Replaces what the field named `name` holds with `text`.
pub fn retype(name: &str, text: &str, cx: &mut VisualTestContext) {
    tab_to("TextInput", name, cx);
    cx.simulate_keystrokes("secondary-a backspace");
    if !text.is_empty() {
        cx.simulate_input(text);
    }
    cx.run_until_parked();
}
