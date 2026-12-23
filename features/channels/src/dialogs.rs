//! The channel dialogs, in one slot (docs/04 §9.9 *Dialog and alert dialog*), and the
//! channel changes that need none (join, hide, star, move between sections, collapse):
//!
//! - **Create a channel** ([`ChannelDialogs::create`]): the sample's dialog
//!   ([`crate::create`]); the channel opens once the server made it.
//! - **Add people** to a private channel ([`crate::add_people`]).
//! - **Edit channel**, **Archive channel**, **Leave** a private channel, and the sections'
//!   **New section**, **Rename section** and **Remove section** ([`crate::forms`]).
//!
//! Where to go next is the host's: [`ChannelsEvent`]. A failure stays in the dialog, said where
//! it happened (the field's error, or the alert's line), and the dialog is usable again; a
//! change without a dialog that the server refuses is announced.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, EventEmitter, FocusHandle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use kizuna_client_view::channels::words::{CANCEL, CREATE, CREATE_TITLE};
use kizuna_session::{
    CategoryId, CommandId, ConversationReply, Intent, Outcome as Answer, Reply, Session,
    SessionEvent, WorkspaceId,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::TextField;
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Outcome, Slot, dialog_action};

use crate::ChannelsEvent;
use crate::add_people::Adding;
use crate::create::{CreateView, Made, Submitted};

/// Create a channel's button.
const CREATE_ID: &str = "create-channel-create";

/// What the command on its way was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    Create(WorkspaceId),
    /// Saved in a dialog with a field (edit, a section's name).
    Field,
    /// Confirmed in an alert (archive, leave, remove a section).
    Alert,
    /// No dialog: join, leave, hide, show.
    Quiet,
}

/// The channel dialogs' slot. Render it as the host root's last child.
pub struct ChannelDialogs {
    pub(crate) session: Entity<Session>,
    pub(crate) slot: Slot<Dialog>,
    pub(crate) create: Option<Entity<CreateView>>,
    /// The window Create a channel is open in.
    window: Option<AnyWindowHandle>,
    /// The people being added to private channels ([`crate::add_people`]): by the dialog
    /// opened last, and by those closed whose people aren't all answered yet.
    pub(crate) adding: Vec<Adding>,
    /// A dialog's fields: Edit channel's name and topic, a section's name.
    pub(crate) fields: Vec<Entity<TextField>>,
    /// An alert's failure, drawn in its body.
    pub(crate) problem: Rc<RefCell<Option<SharedString>>>,
    pub(crate) asked: Option<(CommandId, Asked)>,
    /// Quiet commands on their way.
    pub(crate) quiet: Vec<CommandId>,
    _replies: Subscription,
}

impl EventEmitter<ChannelsEvent> for ChannelDialogs {}

impl ChannelDialogs {
    /// The dialogs on `session`; `fallback` takes focus if what opened one is gone as it
    /// closes (the host's main pane).
    pub fn new(session: Entity<Session>, fallback: &FocusHandle, cx: &mut Context<Self>) -> Self {
        let replies = cx.subscribe(&session, |d: &mut Self, _, event: &SessionEvent, cx| {
            d.replied(event, cx);
        });
        Self {
            session,
            slot: Slot::new(fallback),
            create: None,
            window: None,
            adding: Vec::new(),
            fields: Vec::new(),
            problem: Rc::default(),
            asked: None,
            quiet: Vec::new(),
            _replies: replies,
        }
    }

    /// Whether a dialog is open (tests).
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.slot.is_open()
    }

    /// "Create a channel" in `workspace` with `category` chosen (a category's +, its menu's
    /// Create channel).
    pub fn create_in(
        &mut self,
        workspace: WorkspaceId,
        category: CategoryId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.create(workspace, false, window, cx);
        if let Some(view) = &self.create {
            view.update(cx, |v, cx| v.choose_category(category, cx));
        }
    }

    /// "Create a channel" in `workspace`, on its Category tab if `category`.
    pub fn create(
        &mut self,
        workspace: WorkspaceId,
        category: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = None;
        let session = self.session.clone();
        let view = cx.new(|cx| CreateView::new(session, workspace, category, cx));
        let first = view.read(cx).first_focus(cx);
        let entered = cx.subscribe(&view, move |d: &mut Self, _, _: &Submitted, cx| {
            // Enter in a field: as Create, but the dialog's button didn't run it.
            let _ = d.submit_create(workspace, cx);
        });
        self.create = Some(view.clone());
        self.window = Some(window.window_handle());
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                let body = view.clone();
                Dialog::new(CREATE_TITLE, cx)
                    .size(DialogSize::Large)
                    .body(move |_, _| body.clone().into_any_element())
                    .actions(
                        [
                            dialog_action("create-channel-cancel", CANCEL),
                            dialog_action(CREATE_ID, CREATE)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.submit_create(workspace, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first)
            },
            window,
            cx,
        );
        self.slot.keep(entered);
    }

    /// Create: the channel or category asked for, once checked.
    fn submit_create(&mut self, workspace: WorkspaceId, cx: &mut Context<Self>) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        let Some(view) = self.create.clone() else {
            return Outcome::Stay;
        };
        let Some(made) = view.update(cx, |v, cx| v.submit(cx)) else {
            self.focus_problem(false, cx);
            return Outcome::Stay;
        };
        let intent = match made {
            Made::Channel {
                name,
                kind,
                topic,
                category,
                private,
                members,
            } => Intent::CreateChannel {
                workspace,
                name,
                kind,
                category,
                topic,
                private,
                members,
            },
            Made::Category { name } => Intent::CreateCategory { workspace, name },
        };
        self.send(intent, Asked::Create(workspace), cx)
    }

    /// Focus to what Create a channel says is wrong: a form longer than its dialog scrolls it
    /// into sight. A `late` one (the server's) moves focus only from Create: the person may be
    /// typing elsewhere by then.
    fn focus_problem(&self, late: bool, cx: &mut Context<Self>) {
        let (Some(view), Some(window)) = (self.create.clone(), self.window) else {
            return;
        };
        let dialog = self.slot.view().cloned();
        // Its window may be drawing or running the press that asked.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let on_create = |d: &Entity<Dialog>| d.read(cx).action_focused(CREATE_ID, window);
                if late && !dialog.as_ref().is_some_and(on_create) {
                    return;
                }
                let at = view.read(cx).problem_focus(cx);
                window.focus(&at, cx);
            });
        });
    }

    /// Hands the engine `intent`: busy until the server answers, or the refusal said.
    pub(crate) fn send(&mut self, intent: Intent, asked: Asked, cx: &mut Context<Self>) -> Outcome {
        let answer = self.session.update(cx, |s, cx| s.handle(intent, cx));
        match answer {
            Answer::Sent(id) if asked == Asked::Quiet => {
                self.quiet.push(id);
                Outcome::Stay
            }
            Answer::Sent(id) => {
                self.asked = Some((id, asked));
                Outcome::Busy
            }
            Answer::Refused(refusal) => {
                self.say(asked, refusal.message().to_owned().into(), cx);
                if matches!(asked, Asked::Create(_)) {
                    self.focus_problem(false, cx);
                }
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// The server answered a command on its way: the dialog closes and the host goes on, or
    /// it stays and says why.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.person_answered(*id, result, cx) {
            return;
        }
        if let Some(at) = self.quiet.iter().position(|q| q == id) {
            self.quiet.swap_remove(at);
            if let Err(error) = result {
                self.say(Asked::Quiet, error.message().to_owned().into(), cx);
            }
            return;
        }
        let Some((asked_id, asked)) = self.asked else {
            return;
        };
        if *id != asked_id {
            return;
        }
        self.asked = None;
        let Some(dialog) = self.slot.view().cloned() else {
            return;
        };
        match result {
            Ok(reply) => {
                dialog.update(cx, |d, cx| d.finish(true, cx));
                if let (
                    Asked::Create(workspace),
                    Reply::Conversation(ConversationReply::ChannelCreated(channel)),
                ) = (asked, reply)
                {
                    cx.emit(ChannelsEvent::Open {
                        workspace,
                        channel: channel.id,
                    });
                }
            }
            Err(error) => {
                self.say(asked, error.message().to_owned().into(), cx);
                if matches!(asked, Asked::Create(_)) {
                    self.focus_problem(true, cx);
                }
                dialog.update(cx, |d, cx| d.finish(false, cx));
            }
        }
    }

    /// Says `why` where the dialog for `asked` shows a problem (announced, without one).
    pub(crate) fn say(&mut self, asked: Asked, why: SharedString, cx: &mut Context<Self>) {
        match asked {
            Asked::Create(_) => {
                if let Some(view) = &self.create {
                    view.update(cx, |v, cx| v.set_problem(why, cx));
                }
            }
            Asked::Field => {
                if let Some(field) = self.fields.first() {
                    let editor = field.read(cx).editor().clone();
                    editor.update(cx, |e, cx| e.set_error(Some(why), cx));
                }
            }
            Asked::Alert => {
                self.problem.replace(Some(why));
                if let Some(dialog) = self.slot.view() {
                    dialog.update(cx, |_, cx| cx.notify());
                }
            }
            Asked::Quiet => {
                self.session.update(cx, |s, cx| s.announce(why, true, cx));
            }
        }
    }
}

impl Render for ChannelDialogs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().absolute().children(self.slot.render())
    }
}
