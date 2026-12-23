//! A workspace's picture (its uploaded icon, slice 11.5) as the kit draws it, wherever the
//! workspace shows its face: the rail's tile (G125) and Overview's preview (G70). It is read
//! like a file through the session's reader (batch 1b's `Session::file_reader`, which stops
//! once the picture is drawn nowhere), at most a picture's bytes, and filed under the icon's
//! id, so a new picture is a new picture.
//!
//! As a message's pictures are, it is read only once its download link is known: the first
//! time an icon is wanted its link is asked for (`MediaIntent::ShowFiles`) and the face keeps
//! its initials; the view draws again when the link comes ([`IconSources::watch`]).
//!
//! - **Asked again.** An ask that ended with no link (the request failed, the connection
//!   dropped) is made again when the connection comes back, or at the next change of the
//!   links once [`LINK_ASK_AGAIN`] has passed: never in a loop while the server can't answer.
//! - **Read again.** A picture that couldn't be read (the kit's cache keeps the failure) is
//!   read again when the links change (a new link for it) or the connection comes back.
//! - A link refused, no server to read from, a picture still loading or one that fails: the
//!   initials stay (the kit's fallback).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity};
use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::limits::PICTURE_SIZE_MAX;
use kizuna_client_engine::MediaIntent;
use kizuna_session::{Intent, LINK_ASK_AGAIN, Observed, Session, Status, Topic, observe_topic};
use kizuna_ui_kit::media::{self, Fetched, MediaSource};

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
    /// The link each kept picture was last read with (a new one: read again if it failed).
    links: HashMap<AttachmentId, Option<String>>,
    /// Icons waiting for their link, and when their link was last asked for.
    asked: HashMap<AttachmentId, Instant>,
    /// Was connected when last looked.
    connected: bool,
    /// When the view is woken to ask again for a link whose ask ended without one.
    wake: Option<Instant>,
}

impl IconSources {
    /// Keeps `view`'s pictures (`sources`) up to date with the session: a link that came, an ask
    /// to make again, a picture to read again; the view draws again then.
    pub fn watch<V: 'static>(
        session: &Entity<Session>,
        sources: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> [Observed; 2] {
        let links = {
            let session = session.clone();
            observe_topic(
                &session.clone(),
                Topic::Downloads,
                cx,
                move |view, _, cx| {
                    if sources(view).links_changed(&session, cx) {
                        cx.notify();
                    }
                    // An ask that ended without a link, still connected: the view draws again
                    // when it may be made again (it is made as the view draws).
                    let now = cx.background_executor().now();
                    if let Some(wait) = sources(view).wake_due(&session, now, cx) {
                        cx.spawn(async move |view, cx| {
                            cx.background_executor().timer(wait).await;
                            let _ = view.update(cx, |_, cx| cx.notify());
                        })
                        .detach();
                    }
                },
            )
        };
        let connection = {
            let session = session.clone();
            observe_topic(
                &session.clone(),
                Topic::Connection,
                cx,
                move |view, _, cx| {
                    if sources(view).connection_changed(&session, cx) {
                        cx.notify();
                    }
                },
            )
        };
        [links, connection]
    }

    /// `icon`'s source once its link is known; until then `None`, its link asked for (after
    /// this frame) unless an ask is on its way or was made lately.
    pub fn get(
        &mut self,
        icon: AttachmentId,
        session: &Entity<Session>,
        cx: &mut App,
    ) -> Option<MediaSource> {
        if let Some(kept) = self.kept.get(&icon) {
            return kept.clone();
        }
        let downloads = session.read(cx).downloads();
        if !downloads.known(icon) {
            let asking = downloads.asking(icon);
            let now = cx.background_executor().now();
            let due = self
                .asked
                .get(&icon)
                .is_none_or(|at| now.saturating_duration_since(*at) >= LINK_ASK_AGAIN);
            if !asking && due {
                self.asked.insert(icon, now);
                let session = session.clone();
                cx.defer(move |cx| {
                    session.update(cx, |s, cx| {
                        let files = vec![icon];
                        s.handle(Intent::Media(MediaIntent::ShowFiles { files }), cx);
                    });
                });
            } else {
                self.asked.entry(icon).or_insert(now);
            }
            return None;
        }
        self.asked.remove(&icon);
        let now = session.read(cx).now(cx);
        let link = downloads.link(icon, now).map(str::to_owned);
        self.links.insert(icon, link);
        let source = icon_source(session, icon, cx);
        self.kept.insert(icon, source.clone());
        source
    }

    /// The links changed: whether the view draws again (a link came for an icon waiting, an
    /// ask ended without one and may be made again). A picture that couldn't be read is read
    /// again with its new link.
    fn links_changed(&mut self, session: &Entity<Session>, cx: &mut App) -> bool {
        let s = session.read(cx);
        let now = s.now(cx);
        let downloads = s.downloads();
        let came = self.asked.keys().any(|icon| downloads.known(*icon));
        let ended = self
            .asked
            .keys()
            .any(|icon| !downloads.known(*icon) && !downloads.asking(*icon));
        // Pictures whose link is new.
        let mut renewed = Vec::new();
        for (icon, seen) in &mut self.links {
            let link = downloads.link(*icon, now).map(str::to_owned);
            if link.is_some() && *seen != link {
                *seen = link;
                renewed.push(*icon);
            }
        }
        let mut retried = false;
        for icon in renewed {
            if let Some(Some(source)) = self.kept.get(&icon) {
                retried |= media::retry(source, cx);
            }
        }
        came || ended || retried
    }

    /// How long until an icon whose ask ended without a link may be asked again, unless a wake
    /// is set for then already.
    fn wake_due(&mut self, session: &Entity<Session>, now: Instant, cx: &App) -> Option<Duration> {
        let downloads = session.read(cx).downloads();
        let due = self
            .asked
            .iter()
            .filter(|(icon, _)| !downloads.known(**icon) && !downloads.asking(**icon))
            .map(|(_, at)| *at + LINK_ASK_AGAIN)
            .min()?;
        if self.wake.is_some_and(|wake| wake > now && wake <= due) {
            return None;
        }
        self.wake = Some(due);
        Some(due.saturating_duration_since(now))
    }

    /// The connection came back: asks are made again at once, and pictures that couldn't be
    /// read are read again. Whether the view draws again.
    fn connection_changed(&mut self, session: &Entity<Session>, cx: &mut App) -> bool {
        let connected = matches!(session.read(cx).status(), Status::Connected { .. });
        let came_back = connected && !self.connected;
        self.connected = connected;
        if !came_back {
            return false;
        }
        let waiting = !self.asked.is_empty();
        self.asked.clear();
        let retried = self.retry_failed(cx);
        waiting || retried
    }

    /// Forgets the kit's failures of the pictures kept, so they are read again when drawn.
    fn retry_failed(&self, cx: &mut App) -> bool {
        let mut any = false;
        for source in self.kept.values().flatten() {
            any |= media::retry(source, cx);
        }
        any
    }

    /// Forgets the pictures no longer shown (`shown`: the icons the view has now).
    pub fn keep(&mut self, shown: impl IntoIterator<Item = AttachmentId>) {
        let shown: HashSet<AttachmentId> = shown.into_iter().collect();
        self.kept.retain(|icon, _| shown.contains(icon));
        self.links.retain(|icon, _| shown.contains(icon));
        self.asked.retain(|icon, _| shown.contains(icon));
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
