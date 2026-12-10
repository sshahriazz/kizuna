//! The Gallery pages of the calendar, the date picker and the time field: live, on a fixed
//! today (10 December 2026) so the pages and their snapshots don't change with the clock.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, div,
};

use super::day::{Day, Time};
use super::locale::HourCycle;
use super::{Calendar, DatePicker, Matcher, TimeField};
use crate::ActiveTheme as _;
use crate::button::preview::row;
use crate::form::form_field;
use crate::overlay::Kind;
use crate::overlay::surface::surface;
use crate::registry::{Component, Scope, Status};

/// The Gallery's today.
fn today() -> Day {
    Day::from_days(20_797)
}

/// A day of the Gallery's month.
fn december(day: u8) -> Day {
    Day::new(2026, 12, day).unwrap_or_else(today)
}

impl Component for Calendar {
    const NAME: &'static str = "Calendar";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A month of days to choose one from (docs/04 §9.3), \
        the date picker's popup: one Tab stop whose cursor is drawn with the focus ring and \
        heard as the grid's current day; arrows, Home, End, Page Up and Page Down move it, \
        Enter or Space choose. Weekday names and the first day of the week are the locale's.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let calendar = window.use_keyed_state("calendar-preview", cx, |_, cx| {
            let mut calendar = Calendar::new("Due date", today(), cx);
            calendar.set_unavailable(
                Some(Matcher::Outside {
                    before: Some(december(3)),
                    after: None,
                }),
                cx,
            );
            calendar.set_chosen(Some(december(12)), cx);
            calendar
        });
        let theme = Arc::clone(cx.theme());
        // On a popover's surface, as the date picker shows it.
        let panel = surface(Kind::Popover, &theme)
            .p(theme.space.s3)
            .rounded(theme.radius.lg)
            .child(calendar);
        div()
            .child(row(
                "Live: today is 10 December, 12 December is chosen, days before 3 December \
                 can't be chosen",
                [panel],
                &theme,
            ))
            .into_any_element()
    }
}

impl Component for DatePicker {
    const NAME: &'static str = "Date picker";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A text field holding a date as the locale writes it, \
        with a calendar button that opens the calendar in a popover (docs/04 §9.3). A date \
        can be picked by the keyboard alone, or typed.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let chosen = window.use_keyed_state("date-picker-preview-chosen", cx, |window, cx| {
            let mut picker = DatePicker::new("Due date", today(), window, cx);
            picker.set_value(Some(december(12)), cx);
            picker
        });
        let empty = window.use_keyed_state("date-picker-preview-empty", cx, |window, cx| {
            DatePicker::new("Hold until", today(), window, cx)
        });
        let theme = Arc::clone(cx.theme());
        let field = |id: &'static str, label: &'static str, picker: Entity<DatePicker>| {
            div()
                .w(theme.size.field_max)
                .child(form_field(id, label).control(picker))
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "A date chosen: the button is named with it",
                [field("date-picker-due", "Due date", chosen)],
                &theme,
            ))
            .child(row(
                "Empty: an example date as the placeholder",
                [field("date-picker-hold", "Hold until", empty)],
                &theme,
            ))
            .into_any_element()
    }
}

impl Component for TimeField {
    const NAME: &'static str = "Time field";
    const SCOPE: Scope = Scope::TextEntry;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A time of day in hour and minute segments (docs/04 \
        §9.3): one Tab stop; arrows move between the segments and step them, digits type \
        into them.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let start = Time::new(9, 30).unwrap_or_default();
        let end = Time::new(17, 45).unwrap_or_default();
        let day = window.use_keyed_state("time-field-preview-24", cx, |_, cx| {
            TimeField::new("Start time", start, cx).clock(HourCycle::H23)
        });
        let half = window.use_keyed_state("time-field-preview-12", cx, |_, cx| {
            TimeField::new("End time", end, cx).clock(HourCycle::H12)
        });
        let theme = Arc::clone(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "A 24-hour clock",
                [form_field("time-field-start", "Start time").control(day)],
                &theme,
            ))
            .child(row(
                "A 12-hour clock: AM or PM after the minutes",
                [form_field("time-field-end", "End time").control(half)],
                &theme,
            ))
            .into_any_element()
    }
}
