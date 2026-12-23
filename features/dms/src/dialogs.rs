//! The DM dialogs, in one slot (docs/04 §9.9 *Dialog and alert dialog*, §9.11 "new DM or group
//! DM picker"):
//!
//! - **New message** (⌘N, the list's and the sidebar's +): the picker ([`PeoplePicker`]); Go
//!   opens the DM (or group) with exactly those chosen, at once if the list has it, else once
//!   the server made it (the dialog busy meanwhile).
//! - **Add people** (the header's): a group's picker adds the people chosen, and says that they
//!   read what was said before; a DM's starts a
//!   new message with the person chosen already, so Go makes a group.
//! - **Rename group**: the name (empty: named after the people), Save.
//! - **Leave group**: an alert dialog; its danger action leaves, then the DM list shows.
//! - **A profile's Message** (S11, [`DmDialogs::message`]): no dialog; the DM with that person
//!   opens, at once if the list has it, else once the server made it.
//!
//! Where to go next is the host's: [`DmsEvent`]. A failure stays in the dialog, said where it
//! happened (the field's error, or the alert's line), and the dialog is usable again.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use kizuna_client_core::backend::Dm;
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::dms::{Picked, Picker, PickerMode, title};
use kizuna_session::{
    ChannelId, CommandId, ConversationReply, Intent, Outcome as Answer, PeoplePicker,
    PeoplePickerEvent, PersonId, Reply, Session, SessionEvent,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Outcome, Slot, dialog_action};
use kizuna_ui_kit::prelude::{ActiveTheme as _, Tone};
use kizuna_ui_kit::text::{muted, toned};

use crate::words::{
    CANCEL, CHOOSE_SOMEONE, GROUP_NAME, GROUP_NAME_HINT, LEAVE, LEAVE_BODY, RENAME, SAVE,
    leave_title,
};

/// Where the host goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmsEvent {
    /// The DM (or group) on `ChannelId`: made, found, or picked from a list.
    Open(ChannelId),
    /// Every direct message: ⌘⇧K, or a group just left.
    All,
}

/// What the command on its way was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Open,
    Add,
    Rename,
    Leave,
}

/// The DM dialogs' slot. Render it as the host root's last child.
pub struct DmDialogs {
    session: Entity<Session>,
    slot: Slot<Dialog>,
    picker: Option<Entity<PeoplePicker>>,
    /// The rename dialog's field.
    name: Option<Entity<TextField>>,
    /// The leave dialog's failure, drawn in its body.
    problem: Rc<RefCell<Option<SharedString>>>,
    asked: Option<(CommandId, Asked)>,
    /// A profile's Message on its way ([`DmDialogs::message`]).
    messaging: Option<CommandId>,
    _replies: Subscription,
}

impl EventEmitter<DmsEvent> for DmDialogs {}

impl DmDialogs {
    /// The dialogs on `session`; `fallback` takes focus if what opened one is gone as it
    /// closes (the host's main pane).
    pub fn new(session: Entity<Session>, fallback: &FocusHandle, cx: &mut Context<Self>) -> Self {
        let replies = cx.subscribe(
            &session,
            |dialogs: &mut Self, _, event: &SessionEvent, cx| {
                dialogs.replied(event, cx);
            },
        );
        Self {
            session,
            slot: Slot::new(fallback),
            picker: None,
            name: None,
            problem: Rc::default(),
            asked: None,
            messaging: None,
            _replies: replies,
        }
    }

    /// Whether a dialog is open (tests).
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.slot.is_open()
    }

    /// Every direct message: the host shows the list.
    pub fn all(&mut self, cx: &mut Context<Self>) {
        cx.emit(DmsEvent::All);
    }

    /// The DM with `person` (a profile's Message): opens it if the list has it, else asks the
    /// server for it and opens it once made.
    pub fn message(&mut self, person: PersonId, cx: &mut Context<Self>) {
        let found = {
            let engine = self.session.read(cx).engine();
            engine.dms().with_exactly(&[person]).map(|d| d.channel)
        };
        if let Some(channel) = found {
            cx.emit(DmsEvent::Open(channel));
            return;
        }
        let intent = ConversationIntent::OpenDm {
            people: vec![person],
        };
        let answer = self
            .session
            .update(cx, |s, cx| s.handle(Intent::Conversation(intent), cx));
        if let Answer::Sent(id) = answer {
            self.messaging = Some(id);
        }
    }

    /// The new message picker, with `chosen` chosen already.
    pub fn new_message(
        &mut self,
        chosen: Vec<Picked>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let me = self.session.read(cx).engine().me();
        let picker = Picker::new(PickerMode::New, me).with_chosen(chosen);
        self.open_picker(picker, window, cx);
    }

    /// Add people to the open group; in the open DM, a new message with the person chosen.
    pub fn add_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dm) = self.open_dm(cx) else {
            return;
        };
        if dm.group {
            let me = self.session.read(cx).engine().me();
            let mode = PickerMode::AddTo {
                channel: dm.channel,
                already: dm.participants,
            };
            self.open_picker(Picker::new(mode, me), window, cx);
        } else {
            let chosen = {
                let people = self.session.read(cx).engine().people();
                dm.participants
                    .iter()
                    .map(|p| Picked {
                        id: *p,
                        name: people.name(*p),
                    })
                    .collect()
            };
            self.new_message(chosen, window, cx);
        }
    }

    /// Renames the open group.
    pub fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dm) = self.open_dm(cx).filter(|d| d.group) else {
            return;
        };
        self.asked = None;
        let field = cx.new(|cx| TextField::single_line(GROUP_NAME, cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| {
            e.set_hint(Some(GROUP_NAME_HINT.into()), cx);
            e.type_text(&dm.name, window, cx);
        });
        let entered = cx.subscribe(
            &editor,
            |dialogs: &mut Self, _, event: &TextEditorEvent, cx| {
                if *event == TextEditorEvent::Submit {
                    dialogs.save(cx);
                }
            },
        );
        self.name = Some(field.clone());
        let first = field.read(cx).editor().read(cx).focus_handle().clone();
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                let body = field.clone();
                Dialog::new(RENAME, cx)
                    .body(move |_, _| FormField::text("dm-rename-field", &body).into_any_element())
                    .actions(
                        [
                            dialog_action("dm-rename-cancel", CANCEL),
                            dialog_action("dm-rename-save", SAVE)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.save(cx)).unwrap_or(Outcome::Stay)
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

    /// Asks whether to leave the open group.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dm) = self.open_dm(cx).filter(|d| d.group) else {
            return;
        };
        self.asked = None;
        self.problem.replace(None);
        let question = leave_title(&title(self.session.read(cx).engine(), &dm));
        let (this, problem) = (cx.weak_entity(), Rc::clone(&self.problem));
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                Dialog::new(question, cx)
                    .alert()
                    .body(move |_, cx| {
                        let failed = problem.borrow().clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s2)
                            .child(muted(LEAVE_BODY))
                            .children(failed.map(|why| toned(Tone::Danger, why)))
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("dm-leave-cancel", CANCEL).safe(),
                            dialog_action("dm-leave-confirm", LEAVE)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.confirm_leave(dm.channel, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
            },
            window,
            cx,
        );
    }

    /// The DM open now, if the open conversation is one.
    fn open_dm(&self, cx: &Context<Self>) -> Option<Dm> {
        let engine = self.session.read(cx).engine();
        let channel = engine.messages().open()?;
        engine.dms().get(channel).cloned()
    }

    /// Opens `picker` in the dialog.
    fn open_picker(&mut self, picker: Picker, window: &mut Window, cx: &mut Context<Self>) {
        self.asked = None;
        let (title, submit, notice) = (picker.title(), picker.submit_label(), picker.notice());
        let session = self.session.clone();
        let view = cx.new(|cx| PeoplePicker::new(session, picker, window, cx));
        let first = view.read(cx).field_focus(cx);
        let submitted = cx.subscribe(
            &view,
            |dialogs: &mut Self, _, event: &PeoplePickerEvent, cx| {
                // Enter in the field: as Go, but the dialog's button didn't run it.
                if *event == PeoplePickerEvent::Submit
                    && dialogs.submit(cx) == Outcome::Close
                    && let Some(dialog) = dialogs.slot.view().cloned()
                {
                    dialog.update(cx, |d, cx| d.finish(true, cx));
                }
            },
        );
        self.picker = Some(view.clone());
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                let body = view.clone();
                Dialog::new(title, cx)
                    .size(DialogSize::Large)
                    .body(move |_, cx| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s3)
                            .children(notice.map(|n| muted(n).readable("dm-picker-notice")))
                            .child(body.clone())
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("dm-picker-cancel", CANCEL),
                            dialog_action("dm-picker-go", submit)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.submit(cx))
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
        self.slot.keep(submitted);
    }

    /// The picker's Go (or Add): opens what exists, else asks the server.
    fn submit(&mut self, cx: &mut Context<Self>) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        let Some(view) = self.picker.clone() else {
            return Outcome::Stay;
        };
        let picker = view.read(cx).picker().clone();
        if !picker.ready() {
            view.update(cx, |v, cx| v.set_problem(Some(CHOOSE_SOMEONE.into()), cx));
            return Outcome::Stay;
        }
        let people = picker.chosen_ids();
        let (intent, asked) = match picker.mode() {
            PickerMode::New => {
                let found = {
                    let engine = self.session.read(cx).engine();
                    engine.dms().with_exactly(&people).map(|d| d.channel)
                };
                if let Some(channel) = found {
                    cx.emit(DmsEvent::Open(channel));
                    return Outcome::Close;
                }
                (ConversationIntent::OpenDm { people }, Asked::Open)
            }
            // The channel's own dialog adds to channels.
            PickerMode::ToChannel { .. } | PickerMode::FirstIn { .. } => return Outcome::Stay,
            PickerMode::AddTo { channel, .. } => (
                ConversationIntent::AddToGroupDm {
                    channel: *channel,
                    people,
                },
                Asked::Add,
            ),
        };
        self.send(intent, asked, cx)
    }

    /// The rename dialog's Save.
    fn save(&mut self, cx: &mut Context<Self>) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        let (Some(field), Some(dm)) = (self.name.clone(), self.open_dm(cx)) else {
            return Outcome::Stay;
        };
        let name = field.read(cx).editor().read(cx).editor().plain_text();
        let rename = ConversationIntent::RenameGroupDm {
            channel: dm.channel,
            name: name.trim().to_owned(),
        };
        self.send(rename, Asked::Rename, cx)
    }

    /// The leave dialog's danger action.
    fn confirm_leave(&mut self, channel: ChannelId, cx: &mut Context<Self>) -> Outcome {
        if self.asked.is_some() {
            return Outcome::Busy;
        }
        self.send(
            ConversationIntent::LeaveGroupDm { channel },
            Asked::Leave,
            cx,
        )
    }

    /// Hands the engine `intent`: busy until the server answers, or the refusal said.
    fn send(
        &mut self,
        intent: ConversationIntent,
        asked: Asked,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let answer = self
            .session
            .update(cx, |s, cx| s.handle(Intent::Conversation(intent), cx));
        match answer {
            Answer::Sent(id) => {
                self.asked = Some((id, asked));
                Outcome::Busy
            }
            Answer::Refused(refusal) => {
                self.say(asked, refusal.message().to_owned().into(), cx);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// The server answered the command on its way: the dialog closes and the host goes on, or
    /// it stays and says why.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        if self.messaging == Some(*id) {
            self.messaging = None;
            if let Ok(Reply::Conversation(ConversationReply::Dm(dm))) = result {
                cx.emit(DmsEvent::Open(dm.channel));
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
            // Closed meanwhile: done, and nowhere to go.
            return;
        };
        match result {
            Ok(reply) => {
                dialog.update(cx, |d, cx| d.finish(true, cx));
                match (asked, reply) {
                    (Asked::Open, Reply::Conversation(ConversationReply::Dm(dm))) => {
                        cx.emit(DmsEvent::Open(dm.channel));
                    }
                    (Asked::Leave, _) => cx.emit(DmsEvent::All),
                    _ => {}
                }
            }
            Err(error) => {
                self.say(asked, error.message().to_owned().into(), cx);
                dialog.update(cx, |d, cx| d.finish(false, cx));
            }
        }
    }

    /// Says `why` where the dialog for `asked` shows a problem.
    fn say(&mut self, asked: Asked, why: SharedString, cx: &mut Context<Self>) {
        match asked {
            Asked::Open | Asked::Add => {
                if let Some(view) = &self.picker {
                    view.update(cx, |v, cx| v.set_problem(Some(why), cx));
                }
            }
            Asked::Rename => {
                if let Some(field) = &self.name {
                    let editor = field.read(cx).editor().clone();
                    editor.update(cx, |e, cx| e.set_error(Some(why), cx));
                }
            }
            Asked::Leave => {
                self.problem.replace(Some(why));
                if let Some(dialog) = self.slot.view() {
                    dialog.update(cx, |_, cx| cx.notify());
                }
            }
        }
    }
}

impl Render for DmDialogs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().absolute().children(self.slot.render())
    }
}
