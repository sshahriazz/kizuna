//! The Files panel (C24, slice 11.4; the sample's `messaging.files`): the files sent in a
//! channel or DM, newest first, each with who sent it and when, as its message's card shows it
//! ([`crate::channel::attachments`]), of one kind or all.
//!
//! - **Topics:** [`Topic::ChannelFiles`] of the channel (the files, loading, failure),
//!   [`Topic::People`] (names), [`Topic::Uploads`] (one sent from here), [`Topic::Downloads`]
//!   (the links the previews wait for) and [`Topic::FileSaves`] (downloads and previews under way).
//! - **Window:** only the rows in [`FilesArgs::window`] are built, however many files are
//!   loaded.
//! - **What it costs:** a card's picture is only ever its small preview
//!   ([`crate::channel::attachments::listed`]), and [`FilesModel::to_link`] names the ones in view
//!   without a link: a list never reads the files themselves.

use std::ops::Range;
use std::sync::Arc;

use kizuna_client_core::backend::media::{ChannelFile, FileKind};
use kizuna_client_core::backend::{AttachmentId, ChannelId, MessageId, PersonId};
use kizuna_client_engine::{Engine, Topic};

use super::words::{
    FILES_ALL, FILES_AUDIO, FILES_EMPTY, FILES_HOW, FILES_IMAGES, FILES_NONE_OF_KIND,
    FILES_NONE_OF_KIND_HOW, FILES_OTHER, FILES_VIDEOS, files_label,
};
use crate::channel::Calendar;
use crate::channel::attachments::{AttachmentView, Stores, listed, to_link};
use crate::{Rows, ViewModel, Window};

/// The kinds the panel offers, all first, with their labels.
pub const KINDS: [(FileKind, &str); 5] = [
    (FileKind::Any, FILES_ALL),
    (FileKind::Images, FILES_IMAGES),
    (FileKind::Videos, FILES_VIDEOS),
    (FileKind::Audio, FILES_AUDIO),
    (FileKind::Other, FILES_OTHER),
];

/// Which channel's files, the rows in view, and the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesArgs {
    pub channel: ChannelId,
    pub window: Window,
    pub calendar: Arc<Calendar>,
    pub now_ms: i64,
}

/// A file sent here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileRow {
    /// Where pressing it goes.
    pub message: MessageId,
    pub author_id: PersonId,
    pub author: String,
    /// "Today 09:14".
    pub time: String,
    pub file: AttachmentView,
    /// "File report.pdf, PDF · 2.4 MB, from Priya Raman, Today 09:14".
    pub a11y_label: String,
}

/// Where the list is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesState {
    Loading,
    /// The first page failed: the server's words.
    Failed(String),
    /// None (of the kind chosen): what to say, and under it.
    Empty(&'static str, &'static str),
    Ready,
}

/// The Files panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesModel {
    pub channel: ChannelId,
    /// "Files", or "Files, 12" once all are loaded.
    pub heading: String,
    pub kind: FileKind,
    pub state: FilesState,
    pub rows: Rows<FileRow>,
    /// More are at the server, and none are on their way: ask as the end nears.
    pub more: bool,
    /// The next page is on its way.
    pub loading_more: bool,
    /// A later fetch failed (the server's words): the files shown stay, with Try again.
    pub more_failed: Option<String>,
}

impl FilesModel {
    /// The previews of the rows `range` whose link isn't known yet
    /// (`MediaIntent::ShowFiles`).
    #[must_use]
    pub fn to_link(&self, range: Range<usize>) -> Vec<AttachmentId> {
        range
            .filter_map(|i| self.rows.get(i))
            .flat_map(|row| to_link(std::slice::from_ref(&row.file)))
            .collect()
    }
}

impl ViewModel for FilesModel {
    type Args = FilesArgs;

    fn topics(_engine: &Engine, args: &Self::Args) -> Vec<Topic> {
        vec![
            Topic::ChannelFiles(args.channel),
            Topic::Downloads,
            Topic::FileSaves,
            Topic::People,
            Topic::Uploads,
        ]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.channel_files();
        let channel = args.channel;
        let files = store.files(channel);
        let kind = store.kind(channel).unwrap_or_default();
        let (loaded, fetching) = (store.loaded(channel), store.fetching(channel));
        let next = store.next_page(channel).is_some();
        let error = store.error(channel).filter(|_| !fetching);
        let state = match (loaded, error) {
            (false, Some(why)) => FilesState::Failed(why.to_owned()),
            (false, None) => FilesState::Loading,
            (true, _) if !files.is_empty() => FilesState::Ready,
            // Every one loaded was deleted, and there are older ones.
            (true, _) if next => FilesState::Loading,
            (true, _) if kind == FileKind::Any => FilesState::Empty(FILES_EMPTY, FILES_HOW),
            (true, _) => FilesState::Empty(FILES_NONE_OF_KIND, FILES_NONE_OF_KIND_HOW),
        };
        let stores = Stores {
            uploads: engine.uploads(),
            downloads: engine.downloads(),
            saves: engine.file_saves(),
        };
        let today = args.calendar.day(args.now_ms);
        let rows = Rows::collect(args.window, files.len(), files.iter(), |_, sent| {
            row(engine, sent, stores, &args.calendar, today)
        });
        Self {
            channel,
            heading: files_label((loaded && !next).then_some(files.len())),
            kind,
            state,
            rows,
            more: loaded && next && !fetching && error.is_none(),
            loading_more: loaded && next && fetching,
            more_failed: error.filter(|_| loaded).map(str::to_owned),
        }
    }
}

/// `sent` as its row.
fn row(
    engine: &Engine,
    sent: &ChannelFile,
    stores: Stores<'_>,
    calendar: &Calendar,
    today: i64,
) -> FileRow {
    let author = engine.people().name(sent.author);
    let time = calendar.time(sent.sent_at_ms, today).label;
    let file = listed(&sent.file, stores);
    FileRow {
        message: sent.message,
        author_id: sent.author,
        a11y_label: format!("{}, from {author}, {time}", file.a11y_label),
        author,
        time,
        file,
    }
}
