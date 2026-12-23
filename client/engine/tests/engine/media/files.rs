//! Media (C24), scripted: download links for the files shown, and a
//! channel's files.

use kizuna_client_core::backend::media::{
    ChannelFile, ChannelFilesPage, ChannelFilesQuery, DownloadLink, DownloadLinks, FileKind,
    download_path,
};
use kizuna_client_core::backend::{AttachmentId, MediaCommand, MediaReply};
use kizuna_client_engine::{MediaIntent, Outcome, Topic};

use super::{answer, file, media, sent, sent_one};
use crate::support::*;

#[test]
fn links_are_asked_for_the_files_shown_and_kept_while_good() {
    let (mut e, script) = signed_in();
    let shown: Vec<AttachmentId> = vec![id("cat"), id("dog"), id("cat")];
    let show = || {
        media(MediaIntent::ShowFiles {
            files: shown.clone(),
        })
    };
    assert_eq!(e.handle(show(), at(1)), Outcome::Done);
    let (asked, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::AuthorizeDownloads {
            files: vec![id("cat"), id("dog")]
        })
    );
    assert_eq!(e.handle(show(), at(1)), Outcome::Unchanged, "on their way");
    let cat = format!("{}?token=t", download_path(id("cat")));
    let links = DownloadLinks {
        links: vec![DownloadLink {
            file: id("cat"),
            path: cat.clone(),
            expires_at_ms: 1,
        }],
        refused: vec![id("dog")],
    };
    script.say(Event::Reply(
        asked,
        answer(MediaReply::DownloadLinks(links)),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Downloads]);
    assert_eq!(e.downloads().link(id("cat"), at(2)), Some(cat.as_str()));
    assert!(e.downloads().refused(id("dog")));
    assert_eq!(e.handle(show(), at(2)), Outcome::Unchanged);
    // Turned away: asked for again.
    let failed = media(MediaIntent::DownloadFailed { file: id("cat") });
    assert_eq!(e.handle(failed, at(3)), Outcome::Done);
    assert_eq!(e.poll(at(3)).topics, [Topic::Downloads]);
    assert_eq!(e.handle(show(), at(3)), Outcome::Done);
    assert_eq!(sent(&script).len(), 1);
}

#[test]
fn a_channels_files_come_a_page_at_a_time_and_again_on_reconnecting() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    let fetch = media(MediaIntent::FetchChannelFiles {
        channel: general,
        kind: FileKind::Images,
    });
    let Outcome::Sent(first) = e.handle(fetch, at(1)) else {
        panic!("sent")
    };
    let query = ChannelFilesQuery::first(general, FileKind::Images);
    assert_eq!(
        sent(&script),
        [Command::Media(MediaCommand::FetchChannelFiles(
            query.clone()
        ))]
    );
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::ChannelFiles(general)]
    );
    let more = media(MediaIntent::FetchMoreChannelFiles { channel: general });
    assert_eq!(
        e.handle(more.clone(), at(1)),
        Outcome::Unchanged,
        "none yet"
    );
    let page = ChannelFilesPage {
        files: vec![ChannelFile {
            file: file("cat"),
            message: id("m1"),
            author: ada(),
            sent_at_ms: 1,
        }],
        next_before: Some(id("cat")),
    };
    script.say(Event::Reply(first, answer(MediaReply::ChannelFiles(page))));
    assert_eq!(
        e.poll(at(2)).topics,
        [Topic::Outbox, Topic::ChannelFiles(general)]
    );
    assert_eq!(e.channel_files().files(general).len(), 1);
    assert!(matches!(e.handle(more, at(3)), Outcome::Sent(_)));
    let [Command::Media(MediaCommand::FetchChannelFiles(next))] = &sent(&script)[..] else {
        panic!("the next page")
    };
    assert_eq!(next.before, Some(id("cat")));

    script.say(Event::Welcome(welcome(true)));
    e.poll(at(4));
    let again = sent(&script);
    assert!(
        again.contains(&Command::Media(MediaCommand::FetchChannelFiles(query))),
        "{again:?}"
    );
}

/// Files not shown any more aren't fetched again on reconnecting, however
/// many channels were looked at.
#[test]
fn a_reconnect_asks_only_for_the_files_still_shown() {
    let (mut e, script) = signed_in();
    let show = |channel: &str| {
        media(MediaIntent::FetchChannelFiles {
            channel: ch(channel),
            kind: FileKind::Any,
        })
    };
    let forget = |channel: &str| {
        media(MediaIntent::ForgetChannelFiles {
            channel: ch(channel),
        })
    };
    e.handle(show("general"), at(1));
    assert_eq!(e.handle(forget("general"), at(1)), Outcome::Done);
    assert_eq!(e.handle(forget("general"), at(1)), Outcome::Unchanged);
    e.handle(show("random"), at(1));
    sent(&script);
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let again: Vec<_> = sent(&script)
        .into_iter()
        .filter(|c| matches!(c, Command::Media(MediaCommand::FetchChannelFiles(_))))
        .collect();
    assert_eq!(
        again,
        [Command::Media(MediaCommand::FetchChannelFiles(
            ChannelFilesQuery::first(ch("random"), FileKind::Any)
        ))]
    );
}
