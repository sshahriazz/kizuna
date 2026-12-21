//! A workspace's picture (its uploaded icon, slice 11.5) as the kit draws it, wherever the
//! workspace shows its face: the rail's tile (G125) and Overview's preview of a picture set on
//! another device (G70). It is read like a file through the session's reader (batch 1b's
//! `Session::file_reader`, which stops once the picture is drawn nowhere), at most a picture's
//! bytes, and filed under the icon's id, so a new picture is a new picture.
//!
//! As a message's pictures are, it is read only once its download link is known: the first
//! time an icon is wanted its link is asked for (`MediaIntent::ShowFiles`, once) and the face
//! keeps its initials; the view draws again when the link comes ([`IconSources::link_came`],
//! from `Topic::Downloads`). A link refused, no server to read from, a picture still loading
//! or one that fails: the initials stay (the kit's fallback).

use std::collections::{HashMap, HashSet};

use gpui::{App, Entity};
use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::limits::PICTURE_SIZE_MAX;
use kizuna_client_engine::MediaIntent;
use kizuna_session::{Intent, Session};
use kizuna_ui_kit::media::{Fetched, MediaSource};

/// Where `icon`'s bytes are; `None` without a server to read from.
#[must_use]
pub fn icon_source(session: &Entity<Session>, icon: AttachmentId, cx: &App) -> Option<MediaSource> {
    let reader = session.read(cx).file_reader(icon, PICTURE_SIZE_MAX)?;
    Some(MediaSource::fetch_stoppable(
        format!("workspace-icon:{icon}"),
        move |stop| {
            reader
                .read(stop)
                .map(Fetched::Encoded)
                .map_err(|why| why.to_string())
        },
    ))
}

/// The pictures of the workspaces a view shows, each made once its link is known and kept (not
/// built each frame).
#[derive(Default)]
pub struct IconSources {
    kept: HashMap<AttachmentId, Option<MediaSource>>,
    /// Icons whose links were asked for.
    asked: HashSet<AttachmentId>,
}

impl IconSources {
    /// `icon`'s source once its link is known; until then `None`, its link asked for (once,
    /// after this frame).
    pub fn get(
        &mut self,
        icon: AttachmentId,
        session: &Entity<Session>,
        cx: &mut App,
    ) -> Option<MediaSource> {
        if let Some(kept) = self.kept.get(&icon) {
            return kept.clone();
        }
        if !session.read(cx).downloads().known(icon) {
            if self.asked.insert(icon) {
                let session = session.clone();
                cx.defer(move |cx| {
                    session.update(cx, |s, cx| {
                        let files = vec![icon];
                        s.handle(Intent::Media(MediaIntent::ShowFiles { files }), cx);
                    });
                });
            }
            return None;
        }
        let source = icon_source(session, icon, cx);
        self.kept.insert(icon, source.clone());
        source
    }

    /// Whether an icon waiting for its link now has it: the view draws again (call it when the
    /// session's downloads change).
    #[must_use]
    pub fn link_came(&self, session: &Entity<Session>, cx: &App) -> bool {
        let downloads = session.read(cx).downloads();
        self.asked
            .iter()
            .any(|icon| !self.kept.contains_key(icon) && downloads.known(*icon))
    }

    /// Forgets the pictures no longer shown (`shown`: the icons the view has now).
    pub fn keep(&mut self, shown: impl IntoIterator<Item = AttachmentId>) {
        let shown: HashSet<AttachmentId> = shown.into_iter().collect();
        self.kept.retain(|icon, _| shown.contains(icon));
        self.asked.retain(|icon| shown.contains(icon));
    }

    /// How many pictures are made (tests).
    #[must_use]
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    /// Whether none is made.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}
