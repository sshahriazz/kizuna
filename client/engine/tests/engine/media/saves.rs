//! Media (C24; slice 11.1), scripted: an attachment's Download. Its link
//! is asked for when there is none; the host is told to write it once
//! there is; how far it got and how it ended come back as intents; a link
//! turned away is asked for again once; a refused file fails at once; the
//! `x` stops it; signing out stops every download being written.

use kizuna_client_core::backend::media::{DownloadLink, DownloadLinks, download_path};
use kizuna_client_core::backend::{AttachmentId, MediaCommand, MediaReply};
use kizuna_client_engine::{Effect, Intent, LinkPath, MediaIntent, Mode, Outcome, Topic};
use kizuna_client_store::{SaveFailure, SaveState};

use super::{answer, media, sent_one};
use crate::support::*;

fn save(file: AttachmentId) -> Intent {
    media(MediaIntent::SaveFile {
        file,
        filename: "report.pdf".into(),
        size_bytes: 4800,
    })
}

fn link(file: AttachmentId) -> String {
    format!("{}?token=t", download_path(file))
}

/// The download links for `good`, refusing `refused`, answered to `asked`.
fn links(script: &Script, asked: CommandId, good: &[AttachmentId], refused: &[AttachmentId]) {
    let links = DownloadLinks {
        links: good
            .iter()
            .map(|&file| DownloadLink {
                file,
                path: link(file),
                expires_at_ms: 600_000,
            })
            .collect(),
        refused: refused.to_vec(),
    };
    script.say(Event::Reply(
        asked,
        answer(MediaReply::DownloadLinks(links)),
    ));
}

fn state(e: &Engine, file: AttachmentId) -> Option<SaveState> {
    e.file_saves().get(file).map(|s| s.state.clone())
}

#[test]
fn a_download_asks_for_its_link_then_the_host_writes_it() {
    let (mut e, script) = signed_in();
    let file = id("report");
    assert_eq!(e.handle(save(file), at(1)), Outcome::Done);
    assert_eq!(
        e.handle(save(file), at(1)),
        Outcome::Unchanged,
        "on its way"
    );
    assert_eq!(state(&e, file), Some(SaveState::Waiting));
    let (asked, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::AuthorizeDownloads { files: vec![file] })
    );
    links(&script, asked, &[file], &[]);
    let update = e.poll(at(2));
    assert!(update.topics.contains(&Topic::FileSaves));
    assert_eq!(
        update.effects,
        [Effect::SaveFile {
            file,
            path: LinkPath(link(file)),
            filename: "report.pdf".into(),
            size_bytes: 4800,
        }]
    );
    assert_eq!(state(&e, file), Some(SaveState::Saving { got: 0 }));
    let progress = media(MediaIntent::SaveProgress { file, got: 1200 });
    assert_eq!(e.handle(progress.clone(), at(3)), Outcome::Done);
    assert_eq!(e.handle(progress, at(3)), Outcome::Unchanged);
    assert_eq!(e.poll(at(3)).topics, [Topic::FileSaves]);
    let done = media(MediaIntent::SaveFinished {
        file,
        result: Ok("/Users/ada/Downloads/report.pdf".into()),
    });
    assert_eq!(e.handle(done, at(4)), Outcome::Done);
    assert_eq!(
        state(&e, file),
        Some(SaveState::Saved {
            path: "/Users/ada/Downloads/report.pdf".into()
        })
    );
    // Downloaded again: a link known and good starts it at once.
    assert_eq!(
        e.handle(media(MediaIntent::ForgetSave { file }), at(5)),
        Outcome::Done
    );
    assert!(e.poll(at(5)).effects.is_empty(), "nothing being written");
    assert_eq!(e.handle(save(file), at(6)), Outcome::Done);
    assert!(script.take_sent().is_empty(), "the link is still good");
    assert!(matches!(
        e.poll(at(6)).effects.as_slice(),
        [Effect::SaveFile { .. }]
    ));
}

#[test]
fn a_link_turned_away_is_asked_for_again_once() {
    let (mut e, script) = signed_in();
    let file = id("report");
    e.handle(save(file), at(1));
    let (asked, _) = sent_one(&script);
    links(&script, asked, &[file], &[]);
    e.poll(at(2));
    let gone = |e: &mut Engine| {
        e.handle(
            media(MediaIntent::SaveFinished {
                file,
                result: Err(SaveFailure::Unavailable),
            }),
            at(3),
        )
    };
    assert_eq!(gone(&mut e), Outcome::Done);
    assert_eq!(state(&e, file), Some(SaveState::Waiting));
    let (again, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::AuthorizeDownloads { files: vec![file] })
    );
    links(&script, again, &[file], &[]);
    assert!(matches!(
        e.poll(at(4)).effects.as_slice(),
        [Effect::SaveFile { .. }]
    ));
    // Turned away a second time: it fails, saying the file isn't there.
    gone(&mut e);
    assert_eq!(
        state(&e, file),
        Some(SaveState::Failed(SaveFailure::Unavailable))
    );
}

#[test]
fn a_refused_file_fails_and_no_link_means_unreachable() {
    let (mut e, script) = signed_in();
    let (refused, missing) = (id("secret"), id("missing"));
    e.handle(save(refused), at(1));
    e.handle(save(missing), at(1));
    let asked: Vec<_> = script.take_sent();
    assert_eq!(asked.len(), 2);
    links(&script, asked[0].0, &[], &[refused]);
    links(&script, asked[1].0, &[], &[]);
    e.poll(at(2));
    assert_eq!(
        state(&e, refused),
        Some(SaveState::Failed(SaveFailure::Unavailable))
    );
    assert_eq!(
        state(&e, missing),
        Some(SaveState::Failed(SaveFailure::Unreachable))
    );
}

#[test]
fn stopping_or_signing_out_stops_the_write() {
    let (mut e, script) = signed_in();
    let file = id("report");
    e.handle(save(file), at(1));
    let (asked, _) = sent_one(&script);
    links(&script, asked, &[file], &[]);
    e.poll(at(2));
    assert_eq!(
        e.handle(media(MediaIntent::ForgetSave { file }), at(3)),
        Outcome::Done
    );
    assert_eq!(e.poll(at(3)).effects, [Effect::StopSave { file }]);
    assert_eq!(state(&e, file), None);
    assert_eq!(
        e.handle(media(MediaIntent::ForgetSave { file }), at(3)),
        Outcome::Unchanged
    );
    // Going again, then signed out: stopped and forgotten.
    e.handle(save(file), at(4));
    assert!(matches!(
        e.poll(at(4)).effects.as_slice(),
        [Effect::SaveFile { .. }]
    ));
    e.handle(Intent::SignOut, at(5));
    let update = e.poll(at(5));
    assert!(update.effects.contains(&Effect::StopSave { file }));
    assert_eq!(state(&e, file), None);
}

#[test]
fn the_simulation_has_nothing_to_download_from() {
    let (mut e, _) = engine_in(connected(), Mode::Sample);
    let file = id("report");
    assert_eq!(e.handle(save(file), at(1)), Outcome::Done);
    assert_eq!(
        state(&e, file),
        Some(SaveState::Failed(SaveFailure::Unreachable))
    );
    assert!(e.poll(at(1)).effects.is_empty());
}

#[test]
fn signed_out_nothing_is_downloaded() {
    let (mut e, _) = signed_out();
    assert!(matches!(
        e.handle(save(id("report")), at(1)),
        Outcome::Refused(_)
    ));
}
