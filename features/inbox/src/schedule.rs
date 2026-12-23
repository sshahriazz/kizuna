//! The do not disturb schedule's dialog (docs/04 §9.11 "DND schedule: setting rows, switch,
//! time fields, day chips"; the sample's words): on or off, from and to, the days (a toggle
//! each, Monday to Sunday), the zone the times are in, whether urgent mentions pass, and what
//! that adds up to ("Weekdays, 18:00 to 09:00"). Times, days and urgent wait while it is off.
//! Cancel leaves it as it was; Save sets it, in the zone it was saved in (one saved on another
//! device stays in its zone), else this device's, and closes once the server has it. Refused,
//! or with no connection, the dialog stays with everything in it and says why over its
//! buttons.
//!
//! While it holds alerts the server keeps them and sends one summary when it ends, and others
//! see you as Do not disturb (the owner's decisions: DND hold and summary, DND shown).

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, WeakEntity, Window, div,
};
use kizuna_client_core::backend::{BackendError, CommandId, NotificationPrefs, Status};
use kizuna_client_engine::{Outcome as Sent, ReadStateIntent};
use kizuna_client_view::inbox::schedule::{ScheduleForm, short_day, zone_of, zone_said};
use kizuna_client_view::inbox::words;
use kizuna_session::{Intent, Session, SessionEvent};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::calendar::{Time, TimeField, TimeFieldEvent};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::choice::{checkbox, switch};
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::form::{form_field, setting_row};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::text::toned;

use crate::clock::Clock;
use crate::settings::SlotOf;

/// The schedule being edited: its own view, so each change redraws it alone.
pub struct ScheduleView {
    session: Entity<Session>,
    form: ScheduleForm,
    /// The zone its times are in (`zone_of`), kept on Save.
    zone: String,
    on: FocusHandle,
    urgent: FocusHandle,
    from: Entity<TimeField>,
    to: Entity<TimeField>,
    /// The days' one Tab stop (← → between them).
    days: Entity<RovingList>,
    /// The save on its way.
    saving: Option<CommandId>,
    /// Why the last Save didn't go.
    refused: Option<SharedString>,
    /// The dialog around it, to close once saved.
    dialog: Option<WeakEntity<Dialog>>,
    _fields: [Subscription; 2],
    _session: Subscription,
}

/// `minute` of a day as the time field's value.
fn time(minute: u32) -> Time {
    let (hour, minute) = (minute / 60 % 24, minute % 60);
    Time::new(
        u8::try_from(hour).unwrap_or(0),
        u8::try_from(minute).unwrap_or(0),
    )
    .unwrap_or(Time::MIDNIGHT)
}

/// The time field's value as minutes past midnight.
fn minutes(t: Time) -> u32 {
    u32::from(t.hour()) * 60 + u32::from(t.minute())
}

impl ScheduleView {
    fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let saved = session
            .read(cx)
            .engine()
            .notifications()
            .prefs()
            .schedule
            .clone();
        let form = ScheduleForm::of(saved.as_ref());
        let zone = zone_of(saved.as_ref(), Clock::current(cx).zone());
        let from = cx.new(|cx| TimeField::new(words::FROM, time(form.from_minute), cx));
        let to = cx.new(|cx| TimeField::new(words::TO, time(form.to_minute), cx));
        let fields = [
            cx.subscribe(&from, |v, _, event: &TimeFieldEvent, cx| {
                let TimeFieldEvent::Changed(t) = event;
                v.form.from_minute = minutes(*t);
                v.changed(cx);
            }),
            cx.subscribe(&to, |v, _, event: &TimeFieldEvent, cx| {
                let TimeFieldEvent::Changed(t) = event;
                v.form.to_minute = minutes(*t);
                v.changed(cx);
            }),
        ];
        let names = Clock::current(cx).calendar().words.weekdays.clone();
        let days = cx.new(|cx| {
            let names = names.iter().map(|n| SharedString::from(n.clone()));
            RovingList::new(names.collect::<Vec<_>>(), false, cx)
        });
        let answers = cx.subscribe(&session, |v, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, result) = event
                && v.saving == Some(*id)
            {
                v.answered(result.as_ref().err().map(BackendError::message), cx);
            }
        });
        let view = Self {
            session,
            form,
            zone,
            on: cx.focus_handle().tab_stop(true),
            urgent: cx.focus_handle().tab_stop(true),
            from,
            to,
            days,
            saving: None,
            refused: None,
            dialog: None,
            _fields: fields,
            _session: answers,
        };
        view.set_waiting(cx);
        view
    }

    /// The form as it stands (tests).
    #[must_use]
    pub const fn form(&self) -> &ScheduleForm {
        &self.form
    }

    /// The zone its times are in (tests).
    #[must_use]
    pub fn zone(&self) -> &str {
        &self.zone
    }

    /// The times wait while the schedule is off, as the days and urgent do.
    fn set_waiting(&self, cx: &mut Context<Self>) {
        let off = !self.form.enabled;
        for field in [&self.from, &self.to] {
            field.update(cx, |f, cx| f.set_disabled(off, cx));
        }
    }

    /// Something in the form changed: what the last Save said is over.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
    }

    /// Saves the schedule, in its zone. It waits for the server's answer; with no connection
    /// it isn't sent at all, so what the dialog says is what is so.
    fn save(&mut self, cx: &mut Context<Self>) -> Outcome {
        self.refused = None;
        cx.notify();
        if !matches!(self.session.read(cx).status(), Status::Connected { .. }) {
            self.refused = Some(words::SAVE_OFFLINE.into());
            return Outcome::Stay;
        }
        let prefs = NotificationPrefs {
            schedule: Some(self.form.schedule(&self.zone)),
            ..NotificationPrefs::default()
        };
        let intent = Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs });
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Sent::Sent(id) => {
                self.saving = Some(id);
                Outcome::Busy
            }
            Sent::Refused(refusal) => {
                self.refused = Some(words::save_failed(refusal.message()).into());
                Outcome::Stay
            }
            // It is so already.
            _ => Outcome::Close,
        }
    }

    /// The server's answer: saved, or `why` not.
    fn answered(&mut self, why: Option<&str>, cx: &mut Context<Self>) {
        self.saving = None;
        self.refused = why.map(|why| words::save_failed(why).into());
        let saved = why.is_none();
        if let Some(dialog) = &self.dialog {
            let _ = dialog.update(cx, |d, cx| d.finish(saved, cx));
        }
        cx.notify();
    }

    /// Why Save didn't go, over the dialog's buttons.
    fn notice(&self) -> Option<AnyElement> {
        let why = self.refused.clone()?;
        let alert = div()
            .id("schedule-refused")
            .debug_selector(|| "schedule-refused".into())
            .role(Role::Alert)
            .aria_label(why.clone())
            .child(toned(Tone::Danger, why));
        Some(live(alert, Politeness::Assertive).into_any_element())
    }

    /// The seven days, a toggle each.
    fn day_chips(&self, names: &[String], cx: &mut Context<Self>) -> AnyElement {
        let form = self.form;
        let chips = names.iter().enumerate().map(|(i, name)| {
            let me = cx.weak_entity();
            filter_chip(("schedule-day", i), short_day(name))
                .accessible_name(name.clone())
                .keeps_width()
                .toggle_state(form.has_day(i))
                .disabled(!form.enabled)
                .focusable(&self.days.read(cx).handle(i))
                .on_toggle(move |state, _, cx| {
                    let _ = me.update(cx, |v, cx| {
                        v.form.set_day(i, state.is_on());
                        v.changed(cx);
                    });
                })
        });
        let gap = cx.theme().space.s1;
        let group = div()
            .id("schedule-days")
            .role(Role::Group)
            .aria_label(SharedString::new_static(words::DAYS))
            .flex()
            .flex_wrap()
            .gap(gap)
            .children(chips.collect::<Vec<_>>());
        keyed_keys(group, Axis::Horizontal, &self.days).into_any_element()
    }
}

impl Render for ScheduleView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = Clock::current(cx);
        let form = self.form;
        let me = cx.weak_entity();
        let on = switch("schedule-on", words::SCHEDULE_SWITCH)
            .label_shown(false)
            .toggle_state(form.enabled)
            .focusable(&self.on)
            .on_toggle(move |on, _, cx| {
                let _ = me.update(cx, |v, cx| {
                    v.form.enabled = on;
                    v.set_waiting(cx);
                    v.changed(cx);
                });
            });
        let days = self.day_chips(&clock.calendar().words.weekdays, cx);
        let me = cx.weak_entity();
        let urgent = checkbox("schedule-urgent", words::URGENT)
            .toggle_state(form.urgent)
            .disabled(!form.enabled)
            .focusable(&self.urgent)
            .on_toggle(move |state, _, cx| {
                let _ = me.update(cx, |v, cx| {
                    v.form.urgent = state.is_on();
                    v.changed(cx);
                });
            });
        let zone = zone_said(
            &self.zone,
            clock.zone(),
            clock.offset_s(),
            clock.offset_in(&self.zone),
        );
        let summary = form.summary(&clock.calendar().words);
        let theme = cx.theme();
        let line = |id: &'static str, text: String| {
            div().id(id).child(kizuna_ui_kit::text::secondary(text))
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s4)
            .child(line("schedule-intro", words::SCHEDULE_INTRO.to_owned()))
            .child(
                setting_row("schedule-on-row", words::SCHEDULE_SWITCH)
                    .about(words::SCHEDULE_ABOUT)
                    .control(on),
            )
            .child(
                div()
                    .flex()
                    .gap(theme.space.s4)
                    .child(form_field("schedule-from", words::FROM).control(self.from.clone()))
                    .child(form_field("schedule-to", words::TO).control(self.to.clone())),
            )
            .child(form_field("schedule-days-field", words::DAYS).control(days))
            .child(line("schedule-zone", zone))
            .child(urgent)
            .child(line("schedule-summary", summary))
    }
}

/// Opens the schedule in `owner`'s dialog slot (`slot` finds it), replacing what is open there.
pub fn open<V: 'static>(owner: &mut V, slot: SlotOf<V>, window: &mut Window, cx: &mut Context<V>) {
    let Some(session) = kizuna_session::session(cx) else {
        return;
    };
    slot(owner).open(
        Kind::Dialog,
        slot,
        move |_, cx| {
            let dialog = cx.weak_entity();
            let view = cx.new(|cx| {
                let mut view = ScheduleView::new(session, cx);
                view.dialog = Some(dialog);
                view
            });
            let first = view.read(cx).on.clone();
            let (saving, notice) = (view.clone(), view.clone());
            Dialog::new(words::SCHEDULE_TITLE, cx)
                .body(move |_, _| view.clone().into_any_element())
                .notice(move |_, cx| notice.read(cx).notice())
                .actions(
                    [
                        dialog_action("schedule-cancel", words::CANCEL).safe(),
                        dialog_action("schedule-save", words::SAVE)
                            .variant(ButtonStyle::Primary)
                            .on_press(move |_, cx| saving.update(cx, |v, cx| v.save(cx))),
                    ],
                    cx,
                )
                .focus_first(&first)
        },
        window,
        cx,
    );
}
