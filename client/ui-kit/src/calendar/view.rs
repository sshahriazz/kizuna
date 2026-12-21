//! The calendar (docs/04 §9.3 *Date and time picker*): a month's heading with its paging
//! buttons, then the month as a grid of days that is one Tab stop. The keyboard's day (the
//! cursor) is always set, drawn with `ring-focus` while focus came from the keyboard, and heard
//! as the grid's active descendant: a day cell named in full ("Tuesday, 8 December 2026,
//! today"), heard selected when it is the chosen day. ← → ↑ ↓ move by a day and a week, Home
//! and End to the week's ends, Page Up and Page Down by a month (with Shift a year); Enter or
//! Space choose. A month change is instant (no animation).
//!
//! Its logic is gpui-base's `CalendarState` (`vendored/calendar.rs`); this is its view.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::day::{Day, Weekday};
use super::locale::{DateLocale, date_locale};
use crate::button::{IconButtonSize, icon_button};
use crate::icon::Icon;
use crate::press::{Layers, Paint, Press};
use crate::traits::{Clickable as _, Disableable as _, Selectable as _};
use crate::typography::TypeStyle;
use crate::vendored::calendar::{CalendarState, KeyOutcome, Matcher};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What the calendar tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarEvent {
    /// A day was chosen (a click, Enter or Space).
    Picked(Day),
}

/// A month of days to choose one from. Make it with `cx.new` and [`Calendar::new`].
pub struct Calendar {
    label: SharedString,
    state: CalendarState,
    /// The grid's Tab stop.
    grid: FocusHandle,
    prev: FocusHandle,
    next: FocusHandle,
}

impl EventEmitter<CalendarEvent> for Calendar {}

impl Focusable for Calendar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.grid.clone()
    }
}

impl Calendar {
    /// A calendar named `label` ("Due date") showing `today`'s month, the cursor on today.
    /// Today is the caller's: the app's clock in the person's zone.
    pub fn new(label: impl Into<SharedString>, today: Day, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            state: CalendarState::new(today),
            grid: cx.focus_handle().tab_stop(true),
            prev: cx.focus_handle().tab_stop(true),
            next: cx.focus_handle().tab_stop(true),
        }
    }

    /// The chosen day.
    #[must_use]
    pub const fn chosen(&self) -> Option<Day> {
        self.state.chosen()
    }

    /// The keyboard's day.
    #[must_use]
    pub const fn cursor(&self) -> Day {
        self.state.cursor()
    }

    /// The first day of the month shown.
    #[must_use]
    pub const fn shown_month(&self) -> Day {
        self.state.month()
    }

    /// Today, as the caller last said.
    #[must_use]
    pub const fn today(&self) -> Day {
        self.state.today()
    }

    /// Whether `day` can be chosen.
    #[must_use]
    pub fn can_choose(&self, day: Day) -> bool {
        !self.state.is_unavailable(day)
    }

    /// The grid's focus: it holds focus while its days are moved through.
    #[must_use]
    pub const fn grid_focus(&self) -> &FocusHandle {
        &self.grid
    }

    /// Shows `day` chosen (or nothing chosen), with its month and the cursor on it. Returns
    /// `false`, changing nothing, for a day that can't be chosen.
    pub fn set_chosen(&mut self, day: Option<Day>, cx: &mut Context<Self>) -> bool {
        let set = self.state.set_chosen(day);
        cx.notify();
        set
    }

    /// Moves the cursor to `day` and shows its month (a date typed in the picker's field).
    pub fn show_day(&mut self, day: Day, cx: &mut Context<Self>) {
        self.state.focus_day(day);
        cx.notify();
    }

    /// Today moved on (the app's clock passed midnight).
    pub fn set_today(&mut self, today: Day, cx: &mut Context<Self>) {
        self.state.set_today(today);
        cx.notify();
    }

    /// Days that can't be chosen: shown in `text-disabled`, reached by the keyboard, heard
    /// unavailable, never chosen.
    pub fn set_unavailable(&mut self, matcher: Option<Matcher>, cx: &mut Context<Self>) {
        self.state.set_unavailable(matcher);
        cx.notify();
    }

    /// Shows the month `months` away (the header's buttons).
    pub fn page(&mut self, months: i32, cx: &mut Context<Self>) {
        self.state.page(months);
        cx.notify();
    }

    fn pick(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.grid, cx);
        if self.state.select(day) {
            cx.emit(CalendarEvent::Picked(day));
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let m = keystroke.modifiers;
        if m.control || m.alt || m.platform || m.function {
            return;
        }
        let first = date_locale(cx).first_weekday;
        match self.state.handle_key(&keystroke.key, m.shift, first) {
            KeyOutcome::Unhandled => return,
            KeyOutcome::Picked(day) => cx.emit(CalendarEvent::Picked(day)),
            KeyOutcome::Moved | KeyOutcome::Refused => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The heading and the paging buttons.
    fn header(&self, locale: &DateLocale, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let month = self.state.month();
        let prev = icon_button("calendar-prev", Icon::ChevronLeft, "Previous month")
            .box_size(IconButtonSize::Tool)
            .focusable(&self.prev)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.page(-1, cx)));
        let next = icon_button("calendar-next", Icon::ChevronRight, "Next month")
            .box_size(IconButtonSize::Tool)
            .focusable(&self.next)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.page(1, cx)));
        div()
            .flex()
            .items_center()
            .gap(theme.space.s1)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(theme.space.s1)
                    .type_style(&theme.text.heading)
                    .text_color(theme.colors.text_primary)
                    .child(locale.month_year(month)),
            )
            .child(prev)
            .child(next)
            .into_any_element()
    }

    /// The weekday headers, in the locale's order: short names, named in full.
    fn weekdays(week: [Weekday; 7], locale: &DateLocale, theme: &Theme) -> AnyElement {
        let caption = theme.text.caption.tabular();
        div()
            .id("calendar-weekdays")
            .role(Role::Row)
            .aria_row_index(0)
            .flex()
            .children(week.into_iter().enumerate().map(|(i, weekday)| {
                div()
                    .id(("calendar-weekday", i))
                    .role(Role::ColumnHeader)
                    .aria_label(locale.weekday(weekday).clone())
                    .aria_column_index(i)
                    .flex()
                    .justify_center()
                    .w(theme.size.row_menu)
                    .py(theme.space.s1)
                    .type_style(&caption)
                    .text_color(theme.colors.text_muted)
                    .child(locale.weekday_short(weekday).clone())
            }))
            .into_any_element()
    }

    /// One day of the grid: a cell named in full, its look from its layers, the ring while it
    /// is the keyboard's day and focus came from the keyboard.
    fn day_cell(
        &self,
        cell: Cell,
        at: &Frame,
        digits: &TypeStyle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let layers = day_layers(&cell, &theme);
        let mut label = at.locale.long_with_weekday(cell.day);
        if cell.today {
            label = format!("{label}, {}", at.locale.today);
        }
        let ringed = at.ringed && cell.cursor;
        let day = cell.day;
        let press = Press::default()
            .selected(cell.chosen)
            .shows_focus(ringed)
            .disabled(cell.unavailable)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.pick(day, window, cx);
            }));
        let el = div()
            .id(("calendar-day", cell.index))
            .role(Role::GridCell)
            .aria_label(label)
            .aria_column_index(cell.column)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(theme.size.row_menu)
            .rounded_full()
            .when(cell.today, |el| el.border(theme.line.edge))
            .type_style(digits)
            .child(SharedString::from(cell.day.day().to_string()));
        press
            .wire(el, &layers, window, cx)
            // The press core takes the ring off a day that can't be chosen; the keyboard's day
            // still shows where it is.
            .when(ringed && cell.unavailable, |el| {
                el.shadow(theme.shadow.ring_focus.clone())
            })
            .when(at.focused && cell.cursor, |el| el.aria_active_descendant())
            .into_any_element()
    }

    /// The month's weeks, a row each.
    fn weeks(&self, at: &Frame, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let month = self.state.month();
        let weeks = self.state.weeks(at.locale.first_weekday);
        // The day numbers' role: `small`, tabular.
        let digits = cx.theme().text.small.tabular();
        let mut rows = Vec::with_capacity(weeks.len());
        for (w, days) in weeks.iter().enumerate() {
            let mut cells = Vec::with_capacity(days.len());
            for (column, &day) in days.iter().enumerate() {
                let cell = Cell {
                    day,
                    column,
                    index: w * 7 + column,
                    outside: !day.same_month(month),
                    today: day == self.state.today(),
                    chosen: self.state.chosen() == Some(day),
                    cursor: day == self.state.cursor(),
                    unavailable: self.state.is_unavailable(day),
                };
                cells.push(self.day_cell(cell, at, &digits, window, cx));
            }
            rows.push(
                div()
                    .id(("calendar-week", w))
                    .role(Role::Row)
                    .aria_row_index(w + 1)
                    .flex()
                    .children(cells)
                    .into_any_element(),
            );
        }
        rows
    }
}

/// What every day of a frame shares.
struct Frame {
    locale: DateLocale,
    /// The grid holds focus: the cursor's day is its active descendant.
    focused: bool,
    /// ... and focus came from the keyboard: the cursor's day shows the ring.
    ringed: bool,
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let label = self.label.clone();
        crate::focus::name_with(&self.grid, || format!("calendar:{label}"), cx);
        let focused = self.grid.is_focused(window);
        let at = Frame {
            locale: date_locale(cx).clone(),
            focused,
            ringed: focused && crate::focus::rings_shown(window, cx),
        };
        let header = self.header(&at.locale, &theme, cx);
        let weekdays = Self::weekdays(at.locale.week(), &at.locale, &theme);
        let rows = self.weeks(&at, window, cx);
        let month = at.locale.month_year(self.state.month());
        div()
            .id("calendar")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .w(theme.size.row_menu * 7.)
            .child(header)
            .child(
                div()
                    .id("calendar-grid")
                    .role(Role::Grid)
                    .aria_label(month)
                    .aria_row_count(rows.len() + 1)
                    .aria_column_count(7)
                    .track_focus(&self.grid)
                    .on_key_down(cx.listener(Self::on_key))
                    .flex()
                    .flex_col()
                    .child(weekdays)
                    .children(rows),
            )
    }
}

/// Where a day sits and how it shows.
#[derive(Debug, Clone, Copy)]
struct Cell {
    day: Day,
    column: usize,
    /// Its place among the month's days (for its element id).
    index: usize,
    outside: bool,
    today: bool,
    chosen: bool,
    cursor: bool,
    unavailable: bool,
}

/// A day's layers (docs/04 §9.3): `text-primary`, `text-muted` outside the month, today in
/// `accent-text` with a `line-edge` ring in `accent-border`; chosen `accent-solid` with
/// `text-on-accent`; `bg-hover` under the pointer (`accent-solid-hover` on the chosen day),
/// `bg-pressed` pressed; unavailable `text-disabled`.
fn day_layers(cell: &Cell, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let content = if cell.today {
        c.accent_text
    } else if cell.outside {
        c.text_muted
    } else {
        c.text_primary
    };
    let style = Paint::CLEAR.content(content);
    let style = if cell.today {
        style.edge(c.accent_border)
    } else {
        style
    };
    let solid = |fill| Paint::CLEAR.fill(fill).edge(fill);
    let (value, hover, pressed) = if cell.chosen {
        (
            solid(c.accent_solid).content(c.text_on_accent),
            solid(c.accent_solid_hover),
            solid(c.accent_solid_hover),
        )
    } else {
        // Today keeps bg-hover while pressed: accent-text on bg-pressed misses 7:1 in
        // high-contrast dark (the destructive menu row's rule, docs/design/palette_model.py).
        let pressed = if cell.today { c.bg_hover } else { c.bg_pressed };
        (
            Paint::CLEAR,
            Paint::CLEAR.fill(c.bg_hover),
            Paint::CLEAR.fill(pressed),
        )
    };
    Layers {
        style,
        value,
        hover,
        pressed,
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}
