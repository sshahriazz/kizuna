//! Overview (slice 4.6; the sample's `admin.overview`; docs/04 §9.8 *Stat tile and chart*):
//! the workspace's numbers as stat tiles, members by role as a bar chart (heard as a table of
//! the same numbers), the activity over time (coming soon: the server counts no days yet),
//! then its details: name, description (several lines), icon (`overview_icon`), default
//! channel and, for a community, its Discover listing (`overview_owner`), saved together; then
//! the owner, who may hand the workspace to someone who can manage it.
//!
//! **Save** (the sample's): nothing changed, it is disabled ("Nothing has changed yet."); an
//! empty name is said under the field and nothing goes; once the server has it, "Changes
//! saved." shows beside Save (a live line) until the next change. Its failure shows there too.
//! Without Manage workspace everything is disabled, saying why.

use std::path::PathBuf;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Window};
use kizuna_client_core::backend::{
    AttachmentId, WorkspaceCategory, WorkspaceChange, WorkspaceStats,
};
use kizuna_client_engine::{AccessIntent, DirectoryIntent, MessagingIntent};
use kizuna_client_view::admin::overview::{
    CHART_ROWS_LOADING, OverviewArgs, OverviewModel, PictureUpload,
};
use kizuna_client_view::admin::overview_draft::{Field, OverviewDraft};
use kizuna_client_view::admin::{Answer, Loading, Page, words as w};
use kizuna_session::{
    CommandId, Feed, Intent, MessagingReply, Outcome, Reply, Session, SessionEvent, WorkspaceId,
    rendered,
};
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::form::Asking;
use super::{Changes, ask, body, fill, typed};
use crate::names::OVERVIEW_VIEW;

/// Where Save's failure is said: beside it.
pub(super) const SAVE_PLACE: &str = "overview-save";

/// The overview page.
pub(crate) struct OverviewPage {
    pub(super) session: Entity<Session>,
    pub(super) feed: Feed<OverviewModel>,
    stats: Option<CommandId>,
    pub(super) name: Entity<TextField>,
    pub(super) description: Entity<TextField>,
    /// What the person chose and hasn't saved (`None`: as the workspace has it).
    pub(super) chosen: Chosen,
    /// The fields hold what the workspace said last (filled once it is known).
    filled: bool,
    pub(super) changes: Changes,
    /// The save on its way.
    pub(super) saving: Option<CommandId>,
    /// "Changes saved." shows, until the next change.
    pub(super) just_saved: bool,
    /// What the icon's part said last ("Picture set."), or why a picture couldn't be used.
    pub(super) said: Option<Said>,
    /// The square picture made here for the icon, shown while it is the workspace's.
    pub(super) made: Option<PathBuf>,
    /// The icon that picture became once the workspace had it (another device may change it
    /// later: then the server's shows).
    pub(super) made_for: Option<AttachmentId>,
    /// The workspace's picture as the server has it (set on another device, or before this
    /// page opened), read through the session (G70).
    pub(super) icons: crate::IconSources,
    /// A picture sent: the icon it replaces, until the workspace has the new one.
    pub(super) setting_from: Option<Option<AttachmentId>>,
    /// How many roles the chart showed last (its skeleton's rows while it loads again).
    pub(super) chart_rows: usize,
    /// A change sent from the icon's part, and what it says once done.
    pub(super) pending: Option<(CommandId, Said)>,
    /// The transfer on its way, and what the page says once it is done.
    pub(super) handing: Option<(CommandId, SharedString)>,
    /// "Ada Lovelace owns the workspace now.", once the transfer is done.
    pub(super) handed: Option<SharedString>,
    pub(super) dialog: Slot<Dialog>,
    pub(super) asking: Asking,
    pub(super) focus: Focus,
    _subs: Vec<Subscription>,
    _links: kizuna_session::Observed,
}

/// The page's choices not saved yet.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Chosen {
    pub channel: Option<usize>,
    pub colour: Option<Option<u32>>,
    pub public: Option<bool>,
    pub category: Option<WorkspaceCategory>,
    pub language: Option<String>,
}

/// A line the page says: done (a live line) or what went wrong (an error line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Said {
    Done(SharedString),
    Wrong(SharedString),
}

/// The page's Tab stops.
pub(super) struct Focus {
    pub root: FocusHandle,
    pub default_channel: FocusHandle,
    pub colour: FocusHandle,
    pub upload: FocusHandle,
    pub remove: FocusHandle,
    pub retry_picture: FocusHandle,
    pub visibility: FocusHandle,
    pub category: FocusHandle,
    pub language: FocusHandle,
    pub save: FocusHandle,
    pub transfer: FocusHandle,
    /// The owner's row, where focus goes once the workspace is handed on.
    pub owner: FocusHandle,
    pub retry: FocusHandle,
}

fn feed(page: &mut OverviewPage) -> &mut Feed<OverviewModel> {
    &mut page.feed
}

impl OverviewPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = OverviewArgs {
            workspace,
            stats: Answer::Waiting,
        };
        let replies = cx.subscribe_in(&session, window, |page: &mut Self, _, event, window, cx| {
            page.heard(event, window, cx);
        });
        let name = cx.new(|cx| TextField::single_line(w::NAME, cx));
        let description =
            cx.new(|cx| TextField::multi_line(w::DESCRIPTION, w::DESCRIPTION_PLACEHOLDER, cx));
        let edits = [&name, &description].map(|field| {
            let editor = field.read(cx).editor().clone();
            cx.subscribe(
                &editor,
                |page: &mut Self, _, event: &TextEditorEvent, cx| {
                    if matches!(event, TextEditorEvent::Changed) {
                        page.edited(cx);
                    }
                },
            )
        });
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let focus = Focus {
            root: cx.focus_handle(),
            default_channel: stop(cx),
            colour: stop(cx),
            upload: stop(cx),
            remove: stop(cx),
            retry_picture: stop(cx),
            visibility: stop(cx),
            category: stop(cx),
            language: stop(cx),
            save: stop(cx),
            transfer: stop(cx),
            owner: cx.focus_handle(),
            retry: stop(cx),
        };
        // A picture made here goes with the page, unless an upload still streams from it.
        let release = cx.on_release(|page: &mut Self, _| {
            let going = matches!(page.feed.model().picture, PictureUpload::Going { .. });
            if let Some(made) = page.made.take().filter(|_| !going) {
                super::overview_icon::forget(&made);
            }
        });
        // A picture set on another device shows once its link comes (G70).
        let links = kizuna_session::observe_topic(
            &session,
            kizuna_session::Topic::Downloads,
            cx,
            |page: &mut Self, _, cx| {
                if page.icons.link_came(&page.session, cx) {
                    cx.notify();
                }
            },
        );
        let mut subs = vec![replies, release];
        subs.extend(edits);
        let mut page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            stats: None,
            name,
            description,
            chosen: Chosen::default(),
            filled: false,
            changes: Changes::default(),
            saving: None,
            just_saved: false,
            said: None,
            made: None,
            made_for: None,
            icons: crate::IconSources::default(),
            setting_from: None,
            chart_rows: CHART_ROWS_LOADING,
            pending: None,
            handing: None,
            handed: None,
            dialog: Slot::new(&focus.root),
            asking: Asking::default(),
            focus,
            _subs: subs,
            _links: links,
        };
        page.fetch(cx);
        page
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    /// The numbers and the roles' counts.
    pub(super) fn fetch(&mut self, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        self.set_stats(Answer::Waiting, cx);
        let intent = Intent::Messaging(MessagingIntent::FetchWorkspaceStats { workspace });
        self.stats = match ask(&self.session, intent, cx) {
            Outcome::Sent(id) => Some(id),
            _ => None,
        };
        if self.stats.is_none() {
            self.set_stats(Answer::Failed, cx);
        }
        let _ = ask(
            &self.session,
            Intent::Access(AccessIntent::FetchRoles { workspace }),
            cx,
        );
    }

    fn set_stats(&mut self, stats: Answer<WorkspaceStats>, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        self.feed
            .set_args(OverviewArgs { workspace, stats }, feed, cx);
    }

    /// What the session said: the numbers, or the answer to a change sent from here.
    fn heard(&mut self, event: &SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let SessionEvent::Reply(id, result) = event
            && self.stats == Some(*id)
        {
            self.stats = None;
            let stats = match result {
                Ok(Reply::Messaging(MessagingReply::WorkspaceStats(s))) => Answer::Got(*s),
                _ => Answer::<WorkspaceStats>::Failed,
            };
            self.set_stats(stats, cx);
        }
        let Some((id, ok)) = self.changes.heard(event) else {
            return;
        };
        let failure = self.changes.failure.clone();
        self.asking
            .answered(id, ok, failure.clone(), &self.dialog, cx);
        if self.saving == Some(id) {
            self.saving = None;
            if ok {
                self.saved(window, cx);
            }
        }
        if let Some((sent, words)) = self.handing.take() {
            if sent == id {
                self.handed = ok.then_some(words);
                if ok {
                    // Transfer ownership turns disabled: focus goes to the owner's row.
                    self.focus.owner.focus(window, cx);
                }
            } else {
                self.handing = Some((sent, words));
            }
        }
        if let Some((sent, said)) = self.pending.take() {
            if sent == id {
                self.said = Some(if ok {
                    said
                } else {
                    Said::Wrong(failure.unwrap_or_else(|| w::NOT_ALLOWED.into()))
                });
            } else {
                self.pending = Some((sent, said));
            }
        }
        cx.notify();
    }

    /// The server has the changes: the page shows the workspace as it is now, and says so.
    fn saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = Chosen::default();
        self.just_saved = true;
        // Save turns disabled (nothing to save): focus stays on the page, not lost.
        if self.focus.save.is_focused(window) {
            self.focus.root.focus(window, cx);
        }
    }

    /// A field or a choice changed: "Changes saved." goes, and an error under a field is
    /// checked again as the person types (cleared once fixed).
    pub(super) fn edited(&mut self, cx: &mut Context<Self>) {
        self.just_saved = false;
        let model = self.feed.model().clone();
        let problem = self.draft(&model, cx).problem(&model);
        for (field, entity) in [
            (Field::Name, &self.name),
            (Field::Description, &self.description),
        ] {
            let editor = entity.read(cx).editor().clone();
            if editor.read(cx).error().is_some() {
                let now = problem
                    .filter(|(f, _)| *f == field)
                    .map(|(_, why)| SharedString::new_static(why));
                editor.update(cx, |e, cx| e.set_error(now, cx));
            }
        }
        cx.notify();
    }

    /// The settings as the page shows them.
    pub(super) fn draft(&self, model: &OverviewModel, cx: &App) -> OverviewDraft {
        let mut draft = OverviewDraft::of(model);
        draft.name = typed(&self.name, cx);
        draft.description = typed(&self.description, cx);
        let c = &self.chosen;
        if c.channel.is_some() {
            draft.default_channel = c.channel;
        }
        if let Some(colour) = c.colour {
            draft.icon_colour = colour;
        }
        if let Some(public) = c.public {
            draft.public = public;
        }
        if let Some(category) = c.category {
            draft.category = category;
        }
        if let Some(language) = &c.language {
            draft.language.clone_from(language);
        }
        draft
    }

    /// Save: what is wrong is said under its field; otherwise what changed goes, together.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let draft = self.draft(&model, cx);
        if let Some((field, why)) = draft.problem(&model) {
            let entity = match field {
                Field::Name => &self.name,
                Field::Description => &self.description,
            };
            let editor = entity.read(cx).editor().clone();
            editor.update(cx, |e, cx| e.set_error(Some(why.into()), cx));
            let handle = editor.read(cx).focus_handle().clone();
            handle.focus(window, cx);
            return;
        }
        let change = draft.change(&model);
        if change == WorkspaceChange::of(model.workspace) {
            return;
        }
        self.just_saved = false;
        let intent = Intent::Directory(DirectoryIntent::UpdateWorkspace { change });
        self.saving = self.changes.send_at(SAVE_PLACE, &self.session, intent, cx);
    }

    /// Sends a change from the icon's part; `done` is said once it worked.
    pub(super) fn send_part(
        &mut self,
        place: &'static str,
        intent: Intent,
        done: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.said = None;
        match self.changes.send_at(place, &self.session, intent, cx) {
            Some(id) => self.pending = Some((id, Said::Done(done))),
            None => {
                let why = self
                    .changes
                    .failure
                    .take()
                    .unwrap_or_else(|| w::NOT_ALLOWED.into());
                self.said = Some(Said::Wrong(why));
            }
        }
        cx.notify();
    }
}

impl Render for OverviewPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(OVERVIEW_VIEW, cx);
        let model = self.feed.model().clone();
        if !self.filled && model.known {
            self.filled = true;
            fill(&self.name, &model.name, cx);
            fill(&self.description, &model.description, cx);
        }
        if model.chart == Loading::Ready && !model.members_by_role.is_empty() {
            self.chart_rows = model.members_by_role.len();
        }
        // What the page shows now, worked out once a frame.
        let draft = self.draft(&model, cx);
        let numbers = self.numbers(&model, cx);
        let chart = self.chart(&model);
        let activity = self.activity(cx);
        let details = self.details(&model, &draft, cx);
        let listing = self.listing(&model, &draft, cx);
        let save = self.save_row(&model, &draft, cx);
        let owner = self.owner(&model, cx);
        div()
            .id("admin-overview")
            .track_focus(&self.focus.root)
            .size_full()
            .child(
                body(Page::Overview)
                    .children(self.changes.error("overview-failed"))
                    .child(numbers)
                    .child(chart)
                    .child(activity)
                    .child(details)
                    .children(listing)
                    .child(save)
                    .child(owner),
            )
            .children(self.dialog.render())
    }
}
