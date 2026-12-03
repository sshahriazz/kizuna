//! Do-not-disturb schedule (§6.3 "Notifications"): the content of the "Do
//! not disturb schedule" dialog (the shell adds Cancel and Save). A switch
//! turns the schedule on; then from when to when (every 30 minutes), on
//! which days (Monday to Friday at first), in your time zone, and whether
//! urgent mentions still come through. With the switch off the rest is
//! dimmed and out of the Tab order.
//!
//! **Keys.** The switch (Space), From and To (Enter opens a menu of times:
//! ↑ ↓, typing "18" jumps to 18:00, Enter picks), each day (Enter or Space
//! toggles it), then "Let urgent mentions through".

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, Global, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Toggled, Window, div,
    prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::choice::{Check, checkbox, select_button, switch};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, TypographyExt, form, typography};

/// The days of the week, Monday first: short and full names.
pub const DAYS: [(&str, &str); 7] = [
    ("Mon", "Monday"),
    ("Tue", "Tuesday"),
    ("Wed", "Wednesday"),
    ("Thu", "Thursday"),
    ("Fri", "Friday"),
    ("Sat", "Saturday"),
    ("Sun", "Sunday"),
];

/// Minutes between the times offered.
const STEP: u32 = 30;
const DAY: u32 = 24 * 60;

/// "18:00" from minutes since midnight.
#[must_use]
pub fn clock(minutes: u32) -> String {
    let m = minutes % DAY;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// When notifications pause by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub enabled: bool,
    /// Minutes since midnight, your time.
    pub from: u32,
    /// Minutes since midnight; before `from` means the next morning.
    pub to: u32,
    /// Monday first ([`DAYS`]).
    pub days: [bool; 7],
    /// Mentions marked urgent still notify.
    pub urgent: bool,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: true,
            from: 18 * 60,
            to: 9 * 60,
            days: [true, true, true, true, true, false, false],
            urgent: false,
        }
    }
}

impl Schedule {
    /// "Weekdays, 18:00 to 09:00"; "Off" while it is off.
    #[must_use]
    pub fn summary(&self) -> String {
        if !self.enabled {
            return "Off".into();
        }
        let days = match self.days {
            [true, true, true, true, true, true, true] => "Every day".to_owned(),
            [true, true, true, true, true, false, false] => "Weekdays".to_owned(),
            [false, false, false, false, false, true, true] => "Weekends".to_owned(),
            [false, false, false, false, false, false, false] => "No days".to_owned(),
            days => DAYS
                .iter()
                .zip(days)
                .filter(|(_, on)| *on)
                .map(|((short, _), _)| *short)
                .collect::<Vec<_>>()
                .join(", "),
        };
        if self.from == self.to {
            format!("{days}, all day")
        } else {
            format!("{days}, {} to {}", clock(self.from), clock(self.to))
        }
    }
}

#[derive(Default)]
struct Saved(Schedule);

impl Global for Saved {}

/// Your saved schedule (the default until one is saved).
#[must_use]
pub fn saved_schedule(cx: &App) -> Schedule {
    cx.try_global::<Saved>().map(|s| s.0).unwrap_or_default()
}

/// Saves `schedule` (the dialog's Save); the next editor starts from it.
pub fn save_schedule(schedule: Schedule, cx: &mut App) {
    cx.set_global(Saved(schedule));
}

/// What the schedule editor tells the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DndScheduleEvent {
    /// Something changed (the dialog may enable Save).
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    From,
    To,
}

pub struct DndSchedule {
    schedule: Schedule,
    switch: FocusHandle,
    from: FocusHandle,
    from_at: TriggerBounds,
    to: FocusHandle,
    to_at: TriggerBounds,
    days: Vec<FocusHandle>,
    urgent: FocusHandle,
    menu: Slot<ContextMenu>,
}

impl EventEmitter<DndScheduleEvent> for DndSchedule {}

impl Focusable for DndSchedule {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.switch.clone()
    }
}

impl DndSchedule {
    /// The editor, showing your saved schedule.
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            schedule: saved_schedule(cx),
            switch: stop(cx),
            from: stop(cx),
            from_at: TriggerBounds::default(),
            to: stop(cx),
            to_at: TriggerBounds::default(),
            days: (0..DAYS.len()).map(|_| stop(cx)).collect(),
            urgent: stop(cx),
            menu: Slot::default(),
        }
    }

    #[must_use]
    pub fn schedule(&self) -> Schedule {
        self.schedule
    }

    /// "Weekdays, 18:00 to 09:00".
    #[must_use]
    pub fn summary(&self) -> String {
        self.schedule.summary()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(DndScheduleEvent::Changed);
        cx.notify();
    }

    pub fn set_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.schedule.enabled = on;
        self.changed(cx);
    }

    /// Turns day `ix` (Monday is 0) on or off.
    pub fn toggle_day(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(day) = self.schedule.days.get_mut(ix) {
            *day = !*day;
            self.changed(cx);
        }
    }

    fn open_times(&mut self, which: Which, window: &mut Window, cx: &mut Context<Self>) {
        let (label, current, at) = match which {
            Which::From => ("From", self.schedule.from, self.from_at.get()),
            Which::To => ("To", self.schedule.to, self.to_at.get()),
        };
        let items = (0..DAY)
            .step_by(STEP as usize)
            .map(|m| MenuItem::new(m.to_string(), clock(m)).checked(m == current))
            .collect();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below(label, items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            if let Ok(m) = id.parse::<u32>() {
                match which {
                    Which::From => v.schedule.from = m,
                    Which::To => v.schedule.to = m,
                }
            }
            v.menu.close(window, cx);
            v.changed(cx);
        });
        self.menu.keep(picked);
    }
}

impl Render for DndSchedule {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let s = self.schedule;
        let on = s.enabled;
        let open = self.menu.is_open();

        let time = |id: &'static str,
                    label: &'static str,
                    value: u32,
                    handle: &FocusHandle,
                    at: &TriggerBounds,
                    which: Which,
                    cx: &mut Context<Self>| {
            form::field(
                label,
                div()
                    .relative()
                    .child(
                        select_button(id, label, clock(value), handle, &theme)
                            .disabled(!on)
                            .aria_expanded(open)
                            .on_click(cx.listener(move |v, _, w, cx| v.open_times(which, w, cx))),
                    )
                    .child(at.track()),
                &theme,
            )
        };
        let from = time(
            "dnd-from",
            "From",
            s.from,
            &self.from,
            &self.from_at,
            Which::From,
            cx,
        );
        let to = time("dnd-to", "To", s.to, &self.to, &self.to_at, Which::To, cx);

        let days: Vec<_> = DAYS
            .iter()
            .enumerate()
            .map(|(i, (short, long))| {
                let day_on = s.days[i];
                let handle = self.days[i].clone();
                focus::name(&handle, format!("toggle:{long}"), cx);
                div()
                    .id(("dnd-day", i))
                    .debug_selector(move || format!("dnd-day-{i}"))
                    .role(Role::Button)
                    .aria_label(*long)
                    .aria_toggled(if day_on {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .a11y_synthetic_children(move |b| {
                        if !on {
                            b.parent_node().set_disabled();
                        }
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(44.0))
                    .h(px(32.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .type_style(&typography::SMALL)
                    .map(|d| {
                        if day_on {
                            d.bg(c.accent_subtle)
                                .border_color(c.accent_solid)
                                .text_color(c.accent_text)
                        } else {
                            d.border_color(c.border_control)
                                .text_color(c.text_secondary)
                        }
                    })
                    .map(|d| {
                        if on {
                            d.track_focus(&handle)
                                .cursor_pointer()
                                .hover(|s| s.bg(c.bg_hover))
                                .focus_glow(&theme)
                                .on_click(cx.listener(move |v, _, _, cx| v.toggle_day(i, cx)))
                        } else {
                            d.opacity(0.4)
                        }
                    })
                    .child(*short)
            })
            .collect();

        let timezone = mock::person_by_id(mock::ME).timezone;
        let summary = self.summary();
        screen::frame("notifications.dnd-schedule", "your schedule", cx)
            .h_auto()
            .child(
                div()
                    .id("dnd-schedule")
                    .w(px(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(
                                switch(
                                    "dnd-switch",
                                    "Pause notifications on a schedule",
                                    on,
                                    &self.switch,
                                )
                                .on_click(cx.listener(move |v, _, _, cx| v.set_enabled(!on, cx))),
                            )
                            .child(form::hint(
                                "dnd-switch-hint",
                                "While it's on, notifications wait until it ends and you show as Do not disturb.",
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S4))
                            .when(!on, |d| d.opacity(0.4))
                            .child(from)
                            .child(to),
                    )
                    .child(form::field(
                        "Days",
                        div()
                            .id("dnd-days")
                            .role(Role::Group)
                            .aria_label("Days")
                            .flex()
                            .flex_wrap()
                            .gap(px(space::S1_5))
                            .children(days),
                        &theme,
                    ))
                    .child(form::hint(
                        "dnd-timezone",
                        format!("Times are in your time zone, {timezone}."),
                        &theme,
                    ))
                    .child(
                        checkbox(
                            "dnd-urgent",
                            "Let urgent mentions through",
                            if s.urgent { Check::On } else { Check::Off },
                            &self.urgent,
                        )
                        .disabled(!on)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.schedule.urgent = !v.schedule.urgent;
                            v.changed(cx);
                        })),
                    )
                    .child(
                        div()
                            .id("dnd-summary")
                            .role(Role::Status)
                            .aria_label(summary.clone())
                            .pt(px(space::S2))
                            .border_t_1()
                            .border_color(c.border_subtle)
                            .type_style(&typography::SMALL)
                            .text_color(c.text_secondary)
                            .child(summary),
                    ),
            )
            .children(self.menu.render())
    }
}
