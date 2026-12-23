//! Add people to a private channel (G66, owner D8): the shared people picker
//! ([`PeoplePicker`]) in a dialog, for those who manage the channel.
//!
//! - **Who is offered:** the workspace's members, but you and those in the channel as its
//!   details last said. Whoever was added meanwhile by someone else is unharmed: adding only
//!   ever adds (`AccessIntent::AddToChannel`), so they keep the access they have, and asking
//!   twice is asking once.
//! - **What they get:** they read the channel and all that was said in it, and post (in an
//!   announcement channel, read only). The dialog says so.
//! - **One at a time:** each person is asked for on their own. Those the server took go from
//!   the picker; those it refused stay chosen, why is said over the buttons, and the dialog
//!   stays for them.
//!   All in: it closes, and says who was added.
//! - Closed while people are on their way, it still says how that ended, also with another
//!   Add people open since: each answer goes to the dialog that asked.

use gpui::{Context, Entity, EntityId, SharedString, Window};
use kizuna_client_core::backend::PersonId;
use kizuna_client_core::backend::access::AccessLevel;
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::channels::words::{ADD_PEOPLE_READ, CANCEL, added};
use kizuna_client_view::people::{Picked, Picker, PickerMode};
use kizuna_session::{
    BackendError, ChannelId, CommandId, Intent, Outcome as Answer, PeoplePicker, PeoplePickerEvent,
    Reply, WorkspaceId,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{Dialog, DialogSize, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::muted;

use crate::{ChannelDialogs, ChannelsEvent};

/// Nobody chosen yet.
const CHOOSE_SOMEONE: &str = "Choose someone first.";

/// The people one dialog adds to a channel.
pub(crate) struct Adding {
    view: Entity<PeoplePicker>,
    channel: ChannelId,
    level: AccessLevel,
    /// Those asked for and not answered yet.
    asked: Vec<(CommandId, Picked)>,
    /// The dialog it is in: another may have opened since.
    dialog: Option<EntityId>,
    /// The names of those in, and why each of the others isn't, this time.
    took: Vec<String>,
    refused: Vec<String>,
}

impl ChannelDialogs {
    /// Add people to private `channel` of `workspace`, which has `already`; in an announcement
    /// channel they read (`reads`), elsewhere they post too.
    pub fn add_people(
        &mut self,
        (workspace, channel): (WorkspaceId, ChannelId),
        already: Vec<PersonId>,
        reads: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = None;
        let me = self.session.read(cx).engine().me();
        let mode = PickerMode::ToChannel {
            workspace,
            channel,
            already,
        };
        let picker = Picker::new(mode, me);
        let (title, submit) = (picker.title(), picker.submit_label());
        let session = self.session.clone();
        let view = cx.new(|cx| PeoplePicker::new(session, picker, window, cx));
        let first = view.read(cx).field_focus(cx);
        let entered = cx.subscribe(&view, |d: &mut Self, _, event: &PeoplePickerEvent, cx| {
            // Enter in the empty field: as Add, but the dialog's button didn't run it.
            if *event == PeoplePickerEvent::Submit {
                let _ = d.submit_people(cx);
            }
        });
        // Those still on their way from a dialog closed since are said when they are answered.
        self.adding.retain(|a| !a.asked.is_empty());
        self.adding.push(Adding {
            view: view.clone(),
            channel,
            level: if reads {
                AccessLevel::See
            } else {
                AccessLevel::Post
            },
            asked: Vec::new(),
            dialog: None,
            took: Vec::new(),
            refused: Vec::new(),
        });
        let this = cx.weak_entity();
        self.slot.open(
            Kind::Dialog,
            |d: &mut Self| &mut d.slot,
            move |_, cx| {
                let (body, notice) = (view.clone(), view.clone());
                Dialog::new(title, cx)
                    .size(DialogSize::Large)
                    .body(move |_, cx| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s3)
                            .child(muted(ADD_PEOPLE_READ).readable("add-people-read"))
                            .child(PeoplePicker::body(&body))
                            .into_any_element()
                    })
                    .notice(move |_, cx| notice.read(cx).notice(cx))
                    .actions(
                        [
                            dialog_action("add-people-cancel", CANCEL),
                            dialog_action("add-people-add", submit)
                                .variant(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    this.update(cx, |d, cx| d.submit_people(cx))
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
        if let Some(adding) = self.adding.last_mut() {
            adding.dialog = self.slot.view().map(Entity::entity_id);
        }
    }

    /// Add, in the dialog opened last: everyone chosen, each asked for on their own.
    fn submit_people(&mut self, cx: &mut Context<Self>) -> Outcome {
        let Some(adding) = self.adding.last_mut() else {
            return Outcome::Stay;
        };
        if !adding.asked.is_empty() {
            return Outcome::Busy;
        }
        let view = adding.view.clone();
        let chosen = view.read(cx).picker().chosen().to_vec();
        if chosen.is_empty() {
            view.update(cx, |v, cx| v.set_problem(Some(CHOOSE_SOMEONE.into()), cx));
            return Outcome::Stay;
        }
        view.update(cx, |v, cx| v.set_locked(true, cx));
        adding.took.clear();
        adding.refused.clear();
        for person in chosen {
            let intent = Intent::Access(AccessIntent::AddToChannel {
                channel: adding.channel,
                person: person.id,
                level: adding.level,
            });
            match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
                Answer::Sent(id) => adding.asked.push((id, person)),
                Answer::Refused(why) => {
                    view.update(cx, |v, cx| v.refused(person.id, why.message(), cx));
                }
                _ => {}
            }
        }
        if adding.asked.is_empty() {
            view.update(cx, |v, cx| v.set_locked(false, cx));
            return Outcome::Stay;
        }
        Outcome::Busy
    }

    /// The server answered command `id`: true if it was for someone being added.
    pub(crate) fn person_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut all = self.adding.iter().enumerate();
        let Some((of, at)) = all.find_map(|(of, a)| {
            let at = a.asked.iter().position(|(asked, _)| *asked == id)?;
            Some((of, at))
        }) else {
            return false;
        };
        let (_, person) = self.adding[of].asked.swap_remove(at);
        let Picked { id: person, name } = person;
        match result {
            Ok(_) => {
                // In it now, for every dialog on that channel.
                let channel = self.adding[of].channel;
                for a in self.adding.iter().filter(|a| a.channel == channel) {
                    a.view.update(cx, |v, cx| v.added(person, cx));
                }
                self.adding[of].took.push(name);
            }
            Err(error) => {
                let why = error.message();
                let adding = &mut self.adding[of];
                adding.view.update(cx, |v, cx| v.refused(person, why, cx));
                adding.refused.push(format!("{name}: {why}"));
            }
        }
        if self.adding[of].asked.is_empty() {
            self.people_done(of, cx);
        }
        true
    }

    /// Everyone the dialog `of` asked for is answered: it closes if all are in; what it can't
    /// show any more (closed meanwhile) is said.
    fn people_done(&mut self, of: usize, cx: &mut Context<Self>) {
        let adding = &mut self.adding[of];
        let took = std::mem::take(&mut adding.took);
        let refused = std::mem::take(&mut adding.refused);
        let (channel, dialog) = (adding.channel, adding.dialog);
        adding.view.update(cx, |v, cx| v.set_locked(false, cx));
        let open = self.slot.view().filter(|d| Some(d.entity_id()) == dialog);
        let open = open.cloned();
        if open.is_none() {
            self.adding.remove(of);
        }
        let mut said: Vec<String> = Vec::new();
        if !took.is_empty() {
            said.push(added(&took));
            cx.emit(ChannelsEvent::PeopleAdded(channel));
        }
        if open.is_none() {
            said.extend(refused.iter().cloned());
        }
        if !said.is_empty() {
            let urgent = open.is_none() && !refused.is_empty();
            self.session.update(cx, |s, cx| {
                s.announce(SharedString::from(said.join(" ")), urgent, cx);
            });
        }
        if let Some(dialog) = open {
            dialog.update(cx, |d, cx| d.finish(refused.is_empty(), cx));
        }
    }
}
