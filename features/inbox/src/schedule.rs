//! The do not disturb schedule's dialog (docs/04 §9.11 "DND schedule: setting rows, switch,
//! time fields, segmented control (days)"; the sample's words): on or off, from and to, the
//! days (Every day, Weekdays, Weekends), the zone the times are in, whether urgent mentions
//! pass, and what that adds up to ("Weekdays, 18:00 to 09:00"). Cancel leaves it as it was;
//! Save sets it, in the zone it was saved in (one saved on another device stays in its zone),
//! else this device's.
//!
//! While it holds alerts the server keeps them and sends one summary when it ends, and others
//! see you as Do not disturb (the owner's decisions: DND hold and summary, DND shown).

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use kizuna_client_core::backend::NotificationPrefs;
use kizuna_client_engine::ReadStateIntent;
use kizuna_client_view::inbox::schedule::{PRESETS, ScheduleForm, zone_of, zone_said};
use kizuna_client_view::inbox::words;
use kizuna_session::{Intent, Session};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::calendar::{Time, TimeField, TimeFieldEvent};
use kizuna_ui_kit::choice::{checkbox, segment, segmented, switch};
use kizuna_ui_kit::form::{form_field, setting_row};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;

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
    _fields: [Subscription; 2],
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
                cx.notify();
            }),
            cx.subscribe(&to, |v, _, event: &TimeFieldEvent, cx| {
                let TimeFieldEvent::Changed(t) = event;
                v.form.to_minute = minutes(*t);
                cx.notify();
            }),
        ];
        Self {
            session,
            form,
            zone,
            on: cx.focus_handle().tab_stop(true),
            urgent: cx.focus_handle().tab_stop(true),
            from,
            to,
            _fields: fields,
        }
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

    /// Saves the schedule, in its zone.
    fn save(&self, cx: &mut Context<Self>) {
        let prefs = NotificationPrefs {
            schedule: Some(self.form.schedule(&self.zone)),
            ..NotificationPrefs::default()
        };
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::ReadState(ReadStateIntent::SetNotificationPrefs { prefs }),
                cx,
            );
        });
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
                    cx.notify();
                });
            });
        let me = cx.weak_entity();
        let mut days = segmented("schedule-days", words::DAYS)
            .chosen(form.preset())
            .on_change(move |i, _, cx| {
                let _ = me.update(cx, |v, cx| {
                    v.form.choose(i);
                    cx.notify();
                });
            });
        for (name, _) in PRESETS {
            days = days.child(segment(name));
        }
        let me = cx.weak_entity();
        let urgent = checkbox("schedule-urgent", words::URGENT)
            .toggle_state(form.urgent)
            .focusable(&self.urgent)
            .on_toggle(move |state, _, cx| {
                let _ = me.update(cx, |v, cx| {
                    v.form.urgent = state.is_on();
                    cx.notify();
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
            let view = cx.new(|cx| ScheduleView::new(session, cx));
            let first = view.read(cx).on.clone();
            let saving = view.clone();
            Dialog::new(words::SCHEDULE_TITLE, cx)
                .body(move |_, _| view.clone().into_any_element())
                .actions(
                    [
                        dialog_action("schedule-cancel", words::CANCEL).safe(),
                        dialog_action("schedule-save", words::SAVE)
                            .variant(ButtonStyle::Primary)
                            .on_press(move |_, cx| {
                                saving.update(cx, |v, cx| v.save(cx));
                                Outcome::Close
                            }),
                    ],
                    cx,
                )
                .focus_first(&first)
        },
        window,
        cx,
    );
}
