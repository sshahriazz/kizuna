//! Resume (slice 2.4, O1): the person's connection lets go (the computer
//! sleeps) while someone posts in a channel they subscribe to; awake, the
//! session resumes, what was missed is replayed once, before the
//! connection says the replay ended (the welcome names its last seq), and
//! the subscription stands. On a server this is the real thing: the
//! session detached on the goodbye, kept hearing and buffering, and the
//! next `Hello` resumed it.

use kizuna_client_core::backend::{Lifecycle, MessageId, Push, SessionStart, WorkspaceKind};
use kizuna_contract_messaging::mentions::user_token;

use super::{channel_named, channels, create, invite_link, subscribe};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same};

pub(super) const SCENARIOS: &[Scenario] = &[Scenario {
    name: "resume_after_a_blip",
    // About the connection, not a command.
    covers: &[],
    run: resume_after_a_blip,
}];

fn resume_after_a_blip(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    let link = invite_link(w, team.id)?;
    w.me().messaging(subscribe(vec![general]))?;
    w.me().forget_pushes();
    w.me().take_welcomes();

    w.me().lifecycle(Lifecycle::Suspend);
    w.mentions_me(team.id, &link.code, general)?;
    w.me().lifecycle(Lifecycle::Resume);
    w.me().connect()?;
    same!(
        w.me().take_welcomes(),
        vec![SessionStart::Resumed],
        "the session resumed"
    );
    let replay = w.me().expect_replayed("the replay's end")?;
    let text = format!("Over to you, {}.", user_token(w.my_id().as_bytes()));
    let missed = said(w, &text, "the message missed, replayed")?;
    if !replay
        .iter()
        .any(|p| matches!(p, Push::MessagePosted(m, _) if m.id == missed))
    {
        return Err(Failure::new(format!(
            "the message missed came after the replay's end ({} pushes in it)",
            replay.len()
        )));
    }
    w.me().expect_quiet(
        "the message missed twice",
        |p| matches!(p, Push::MessagePosted(m, _) if m.id == missed),
    )?;

    // Its subscription stands: the next comes live, once.
    w.mentions_me(team.id, &link.code, general)?;
    let live = said(w, &text, "the next message, live")?;
    if live == missed {
        return Err(Failure::new("the message missed came again"));
    }
    w.me().expect_quiet(
        "the next message twice",
        |p| matches!(p, Push::MessagePosted(m, _) if m.id == live),
    )?;
    same!(
        w.me().take_welcomes(),
        Vec::<SessionStart>::new(),
        "no new session"
    );
    same!(
        w.me().take_replays()?.len(),
        0,
        "no replay's end told again"
    );
    Ok(())
}

/// The message saying `text` pushed to the person (taken): its id.
fn said(w: &mut dyn World, text: &str, what: &str) -> Result<MessageId, Failure> {
    w.me().expect_push(what, |p| match p {
        Push::MessagePosted(m, _) if m.text() == Some(text) => Some(m.id),
        _ => None,
    })
}
