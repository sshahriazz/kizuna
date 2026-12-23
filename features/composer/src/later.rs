//! The "Add" menu (`plus`; G87): attach files, or send what is written later: in an hour,
//! tomorrow morning, or at a day and time chosen in a dialog. A scheduled message is words alone
//! (the server's rule), so a reply, an edit, a forum post or a message with files says why it
//! can't be one. What is written stays in the field until the server has taken it; then the
//! field empties, as after a send, and the composer says when it goes. It waits in Saved,
//! under Scheduled, where it can be moved or taken back.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, div,
};
use kizuna_client_core::backend::{BackendError, Reply};
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::composer::draft::Draft;
use kizuna_client_view::composer::{schedule, wire, words};
use kizuna_session::{ChannelId, CommandId, Intent, Outcome};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::calendar::{
    DatePicker, DatePickerEvent, Day, Matcher, Time, TimeField, TimeFieldEvent,
};
use kizuna_ui_kit::form::form_field;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, Menu, item, separator};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome as Pressed, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::{SizeClass, WindowClass};

use crate::clock::calendar;
use crate::view::ComposerView;

/// A message being scheduled: on its way to the server.
pub(crate) struct Going {
    id: CommandId,
    channel: ChannelId,
    /// What was written, so the field empties only if it still holds that.
    draft: Draft,
    send_at_ms: i64,
}

impl ComposerView {
    /// `plus`: the "Add" menu, over it.
    pub(crate) fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(channel) = self.channel() else {
            return;
        };
        let empty = self.editor.read(cx).editor().is_empty();
        let blocked = self.cannot_schedule(empty, cx);
        let me = cx.weak_entity();
        let attach = {
            let me = me.clone();
            item("add-files", words::ATTACH_FILES)
                .icon(Icon::Paperclip)
                .on_choose(move |_, cx| {
                    let _ = me.update(cx, Self::pick_files);
                })
        };
        let mut later = item("add-schedule", words::SCHEDULE).icon(Icon::Clock);
        later = match blocked {
            Some(why) => later.disabled(true).reason(why),
            None => {
                let hour = me.clone();
                let morning = me.clone();
                later.submenu([
                    item("add-in-an-hour", words::SCHEDULE_IN_AN_HOUR)
                        .on_choose(move |_, cx| {
                            let _ = hour.update(cx, |view, cx| {
                                let at = schedule::in_an_hour((view.wall)(cx));
                                view.schedule(channel, at, cx);
                            });
                        })
                        .entry(),
                    item("add-tomorrow", schedule::tomorrow_label(&calendar(cx)))
                        .on_choose(move |_, cx| {
                            let _ = morning.update(cx, |view, cx| {
                                let at = schedule::tomorrow(&calendar(cx), (view.wall)(cx));
                                view.schedule(channel, at, cx);
                            });
                        })
                        .entry(),
                    separator(),
                    item("add-choose", words::SCHEDULE_AT)
                        .icon(Icon::Calendar)
                        .on_choose(move |window, cx| {
                            let _ = me.update(cx, |view, cx| view.choose_time(channel, window, cx));
                        })
                        .entry(),
                ])
            }
        };
        let entries = vec![attach.entry(), later.entry()];
        let place = menu::below(self.plus.get());
        self.menu.open(
            Kind::Menu,
            |view: &mut Self| &mut view.menu,
            move |window, cx| Menu::new(words::ADD, entries, place, window, cx),
            window,
            cx,
        );
        cx.notify();
    }

    /// Whether what is written in the open channel is being scheduled.
    pub(crate) fn scheduling_here(&self) -> bool {
        let going = self.scheduling.as_ref().map(|going| going.channel);
        going.is_some() && going == self.channel()
    }

    /// Why what is written (`empty`: nothing) can't be scheduled now, if it can't.
    fn cannot_schedule(&self, empty: bool, cx: &gpui::App) -> Option<&'static str> {
        if self.scheduling.is_some() {
            return Some(words::SCHEDULING);
        }
        // Files still being prepared are files (the model has only those uploading).
        let channel = self.channel()?;
        let why = self.model()?.cannot_schedule(self.mode(), empty);
        let preparing = self.preparing.in_channel(channel).next().is_some();
        let offline = || {
            let connected = self.session.read(cx).engine().status().is_connected();
            (!connected).then_some(words::SCHEDULE_OFFLINE)
        };
        match why {
            Some(words::SCHEDULE_EMPTY) | None if preparing => Some(words::SCHEDULE_FILES),
            why => why.or_else(offline),
        }
    }

    /// "Choose a time…": the dialog.
    fn choose_time(&mut self, channel: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        let me = cx.weak_entity();
        let now_ms = (self.wall)(cx);
        let wall = self.wall.clone();
        self.dialog.open(
            Kind::Dialog,
            |view: &mut Self| &mut view.dialog,
            move |window, cx| {
                let when = cx.new(|cx| When::new(now_ms, window, cx));
                let first = when.read(cx).date.read(cx).editor().clone();
                let first = first.read(cx).focus_handle().clone();
                let (shown, asked, blocked) = (when.clone(), when.clone(), when);
                let clock = wall.clone();
                Dialog::new(words::SCHEDULE_TITLE, cx)
                    .body(move |_, _| shown.clone().into_any_element())
                    .actions(
                        [
                            dialog_action("schedule-cancel", words::CANCEL).safe(),
                            dialog_action("schedule-confirm", words::SCHEDULE_CONFIRM)
                                .variant(ButtonStyle::Primary)
                                .blocked_while(move |cx| {
                                    let at = blocked.read(cx).at(cx);
                                    let now_ms = clock(cx);
                                    at.and_then(|at| schedule::check(at, now_ms))
                                        .err()
                                        .map(SharedString::new_static)
                                })
                                .on_press(move |_, cx| {
                                    let Ok(at) = asked.read(cx).at(cx) else {
                                        return Pressed::Stay;
                                    };
                                    let _ =
                                        me.update(cx, |view, cx| view.schedule(channel, at, cx));
                                    Pressed::Close
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first)
            },
            window,
            cx,
        );
        cx.notify();
    }

    /// Sends what is written in `channel` at `send_at_ms`: it goes to the server, and the field
    /// empties once it is taken. Nothing if another channel shows by now (its words aren't the
    /// ones meant).
    fn schedule(&mut self, channel: ChannelId, send_at_ms: i64, cx: &mut Context<Self>) {
        if self.channel() != Some(channel) {
            return;
        }
        let draft = self.draft(cx);
        // The menu was opened a moment ago: what it offered may no longer hold.
        if let Some(why) = self.cannot_schedule(draft.words.is_empty(), cx) {
            self.refuse(why, cx);
            return;
        }
        let formatted = wire::formatted(&draft.words);
        let intent = MessagingIntent::Schedule {
            channel,
            text: formatted.text(),
            formatted: Some(formatted),
            send_at_ms,
            now_ms: (self.wall)(cx),
        };
        match self.intent(Intent::Messaging(intent), cx) {
            Outcome::Sent(id) => {
                self.refused = None;
                self.scheduled = Some(SharedString::new_static(words::SCHEDULING));
                self.scheduling = Some(Going {
                    id,
                    channel,
                    draft,
                    send_at_ms,
                });
                cx.notify();
            }
            Outcome::Refused(why) => self.refuse(why.message().to_owned(), cx),
            _ => {}
        }
    }

    /// The server answered command `id`: if it was the message being scheduled, the field
    /// empties and the composer says when it goes, or says why it can't.
    pub(crate) fn schedule_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        let Some(going) = self.scheduling.take_if(|going| going.id == id) else {
            return;
        };
        cx.notify();
        let open = self.channel() == Some(going.channel);
        if open {
            self.scheduled = None;
        }
        if let Err(why) = result {
            let why = why.message().to_owned();
            if open {
                self.refuse(why, cx);
            } else {
                self.session.update(cx, |s, cx| s.announce(why, true, cx));
            }
            return;
        }
        // Typed on since: that stays, a message of its own.
        if self.written(going.channel, cx).same(&going.draft) {
            self.sent(going.channel, cx);
        }
        let said = schedule::scheduled(&calendar(cx), going.send_at_ms);
        if open {
            self.scheduled = Some(SharedString::from(said.clone()));
        }
        self.session.update(cx, |s, cx| s.announce(said, false, cx));
    }
}

/// The dialog's fields: a day and a time, on the person's calendar.
struct When {
    date: Entity<DatePicker>,
    time: Entity<TimeField>,
    day: Option<Day>,
    minute: u32,
    _fields: [Subscription; 2],
}

/// `minute` of a day as the time field's value.
fn time(minute: u32) -> Time {
    let part = |n: u32| u8::try_from(n).unwrap_or(0);
    Time::new(part(minute / 60 % 24), part(minute % 60)).unwrap_or(Time::MIDNIGHT)
}

impl When {
    /// Tomorrow morning to begin with; today is the first day that can be chosen.
    fn new(now_ms: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let today = Day::from_days(calendar(cx).day(now_ms));
        let day = today.add_days(1);
        let date = cx.new(|cx| {
            let mut date = DatePicker::new(words::SCHEDULE_DATE, today, window, cx);
            date.set_unavailable(
                Some(Matcher::Outside {
                    before: Some(today),
                    after: Some(today.add_days(schedule::DAYS_AHEAD)),
                }),
                cx,
            );
            date.set_value(Some(day), cx);
            date
        });
        let field = cx.new(|cx| TimeField::new(words::SCHEDULE_TIME, time(schedule::MORNING), cx));
        let fields = [
            cx.subscribe(&date, |when, _, event: &DatePickerEvent, cx| {
                let DatePickerEvent::Changed(day) = *event;
                when.day = day;
                cx.notify();
            }),
            cx.subscribe(&field, |when, _, event: &TimeFieldEvent, cx| {
                let TimeFieldEvent::Changed(t) = *event;
                when.minute = u32::from(t.hour()) * 60 + u32::from(t.minute());
                cx.notify();
            }),
        ];
        Self {
            date,
            time: field,
            day: Some(day),
            minute: schedule::MORNING,
            _fields: fields,
        }
    }

    /// The moment chosen (Unix ms), or what is missing.
    fn at(&self, cx: &gpui::App) -> Result<i64, &'static str> {
        let day = self.day.ok_or(words::SCHEDULE_NO_DATE)?;
        Ok(schedule::at(&calendar(cx), day.to_days(), self.minute))
    }
}

impl Render for When {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gap = cx.theme().space.s4;
        // Side by side they would cut the date off in a narrow window: there, one over the other.
        let narrow = WindowClass::of(window, cx).width == SizeClass::Compact;
        div()
            .flex()
            .when(narrow, |fields| fields.flex_col())
            .gap(gap)
            .child(form_field("schedule-date", words::SCHEDULE_DATE).control(self.date.clone()))
            .child(form_field("schedule-time", words::SCHEDULE_TIME).control(self.time.clone()))
    }
}
