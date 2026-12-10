//! Dates and times (docs/04 §9.3 *Date and time picker*, K21): the [`Calendar`] (a month as a
//! grid of days, one Tab stop, its cursor drawn and heard), the [`DatePicker`] (a text field
//! with a calendar button that opens the calendar in a popover) and the [`TimeField`] (hour and
//! minute segments). Their editing rules are copied from gpui-base 0.13.0's `CalendarState`
//! and `TimeField` (`vendored/`), with R2's findings fixed: the keyboard's day is visible and
//! announced, the grid has day cells, names come from the locale, and a date can be picked by
//! the keyboard alone.
//!
//! Days and times are the kit's own plain values ([`Day`], [`Time`]): no date crate, no clock
//! and no zone; "today" is the caller's. How they are written for people is the
//! [`DateLocale`] the app sets ([`set_date_locale`]); British English until it does.

mod day;
mod locale;
mod picker;
mod preview;
mod time_field;
mod view;

pub use day::{Day, Time, Weekday, days_in_month, is_leap_year};
pub use locale::{DateLocale, DateOrder, HourCycle, date_locale, set_date_locale};
pub use picker::{DatePicker, DatePickerEvent};
pub use time_field::{TimeField, TimeFieldEvent};
pub use view::{Calendar, CalendarEvent};

pub use crate::vendored::calendar::Matcher;
