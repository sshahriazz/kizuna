//! The date picker (docs/04 §9.3 *Date and time picker*): a text field holding the date as the
//! person's locale writes it, in tabular figures, with `calendar` as its trailing icon button.
//! The button opens the calendar in a popover under the field; focus goes to its grid, and
//! the day picked there (by Enter, Space or a click) fills the field, closes the popover and
//! gives focus back to the button. Esc, Tab past its ends or a press outside closes it without
//! picking (the popover's own rules).
//!
//! The date can be typed too, in the locale's numeric order ("08/12/2026"): Enter or leaving
//! the field reads it; a date that can't be read, or can't be chosen, marks the field with an
//! error until it is fixed. The button is named with the date ("Choose a date, 12 December
//! 2026") and heard collapsed or expanded.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div,
};

use super::day::Day;
use super::locale::date_locale;
use super::view::{Calendar, CalendarEvent};
use crate::button::{IconButtonSize, Popup, icon_button};
use crate::icon::Icon;
use crate::overlay::{Kind, Popover, Side, Slot, TriggerBounds};
use crate::traits::Clickable as _;
use crate::vendored::calendar::Matcher;
use crate::{ActiveTheme as _, TextEditor, TextEditorEvent};

/// What the popover is called.
const DIALOG: &str = "Choose a date";

/// What the date picker tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePickerEvent {
    /// The date changed: picked, typed, or cleared (`None`).
    Changed(Option<Day>),
}

/// A date field with its calendar. Make it with `cx.new` and [`DatePicker::new`].
pub struct DatePicker {
    editor: Entity<TextEditor>,
    calendar: Entity<Calendar>,
    /// The calendar button's Tab stop.
    button: FocusHandle,
    trigger: TriggerBounds,
    slot: Slot<Popover>,
    value: Option<Day>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<DatePickerEvent> for DatePicker {}

impl Focusable for DatePicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle().clone()
    }
}

impl DatePicker {
    /// A date field named `label` ("Due date"), empty, its calendar opening on `today`'s
    /// month. Today is the caller's: the app's clock in the person's zone.
    pub fn new(
        label: impl Into<SharedString>,
        today: Day,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = label.into();
        // An example of the format, as the locale writes it: today.
        let example = date_locale(cx).numeric(today);
        let editor = cx.new(|cx| {
            let mut editor = TextEditor::single_line(label.clone(), cx)
                .tabular()
                .placeholder(example);
            editor.set_end_room(true);
            editor
        });
        let calendar = cx.new(|cx| Calendar::new(label, today, cx));
        let picked = cx.subscribe_in(
            &calendar,
            window,
            |this, _, event: &CalendarEvent, window, cx| {
                let CalendarEvent::Picked(day) = *event;
                this.picked(day, window, cx);
            },
        );
        let submitted = cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &TextEditorEvent, _, cx| {
                if *event == TextEditorEvent::Submit {
                    this.read_typed(cx);
                }
            },
        );
        let focus = editor.read(cx).focus_handle().clone();
        let left = cx.on_blur(&focus, window, |this, _, cx| this.read_typed(cx));
        Self {
            editor,
            calendar,
            button: cx.focus_handle().tab_stop(true),
            trigger: TriggerBounds::new(),
            slot: Slot::new(&focus),
            value: None,
            _subscriptions: [picked, submitted, left],
        }
    }

    /// The date shown, if one is.
    #[must_use]
    pub const fn value(&self) -> Option<Day> {
        self.value
    }

    /// The field: its hint, error and events.
    #[must_use]
    pub const fn editor(&self) -> &Entity<TextEditor> {
        &self.editor
    }

    /// The calendar the button opens.
    #[must_use]
    pub const fn calendar(&self) -> &Entity<Calendar> {
        &self.calendar
    }

    /// The calendar button's focus.
    #[must_use]
    pub const fn button_focus(&self) -> &FocusHandle {
        &self.button
    }

    /// The popover is open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.slot.is_open()
    }

    /// Shows `day` (or nothing) without telling the owner: the value the owner keeps.
    pub fn set_value(&mut self, day: Option<Day>, cx: &mut Context<Self>) {
        self.value = day;
        self.write(day, cx);
        cx.notify();
    }

    /// Days that can't be chosen, in the calendar and typed.
    pub fn set_unavailable(&mut self, matcher: Option<Matcher>, cx: &mut Context<Self>) {
        self.calendar
            .update(cx, |calendar, cx| calendar.set_unavailable(matcher, cx));
    }

    /// Opens the calendar on the date shown (or today), focus on its grid; closes it if open.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slot.is_open() {
            self.slot.close(window, cx);
            return;
        }
        let value = self.value;
        self.calendar.update(cx, |calendar, cx| {
            calendar.set_chosen(value, cx);
        });
        let calendar = self.calendar.clone();
        let grid = calendar.read(cx).grid_focus().clone();
        let trigger = self.trigger.get();
        self.slot.open(
            Kind::Popover,
            |picker: &mut Self| &mut picker.slot,
            move |_, cx| {
                let content =
                    move |_: &mut Window, _: &mut App| calendar.clone().into_any_element();
                Popover::new(DIALOG, trigger, Side::Below, content, cx).focus_first(&grid)
            },
            window,
            cx,
        );
    }

    /// A day picked in the calendar: shown, the popover closed (focus back on the button),
    /// the owner told.
    fn picked(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        self.slot.close(window, cx);
        self.commit(Some(day), cx);
    }

    /// Reads what was typed: a day the locale's numeric order gives, or nothing for an empty
    /// field. Anything else marks the field until it is fixed.
    fn read_typed(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).editor().plain_text();
        let text = text.trim();
        let locale = date_locale(cx);
        let typed = if text.is_empty() {
            Ok(None)
        } else {
            match locale.parse(text) {
                Some(day) if self.calendar.read(cx).can_choose(day) => Ok(Some(day)),
                Some(_) => Err(SharedString::from("That date can't be chosen.")),
                None => {
                    let example = locale.numeric(self.calendar.read(cx).today());
                    Err(SharedString::from(format!("Type a date like {example}.")))
                }
            }
        };
        match typed {
            Ok(day) => {
                self.commit(day, cx);
                if let Some(day) = day {
                    self.calendar.update(cx, |c, cx| c.show_day(day, cx));
                }
            }
            Err(error) => self
                .editor
                .update(cx, |editor, cx| editor.set_error(Some(error), cx)),
        }
    }

    /// Shows `day` and tells the owner if it changed.
    fn commit(&mut self, day: Option<Day>, cx: &mut Context<Self>) {
        self.write(day, cx);
        if self.value != day {
            self.value = day;
            cx.emit(DatePickerEvent::Changed(day));
        }
        cx.notify();
    }

    /// The field shows `day` as the locale writes it, with no error.
    fn write(&self, day: Option<Day>, cx: &mut Context<Self>) {
        let text = day.map(|d| date_locale(cx).numeric(d)).unwrap_or_default();
        self.editor.update(cx, |editor, cx| {
            if editor.editor().plain_text() != text {
                editor.update_editor(cx, |e| {
                    e.clear();
                    e.insert_text(&text);
                });
            }
            editor.set_error(None, cx);
        });
    }
}

impl Render for DatePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let name: SharedString = match self.value {
            Some(day) => format!("{DIALOG}, {}", date_locale(cx).long(day)).into(),
            None => DIALOG.into(),
        };
        let button = icon_button("date-picker-button", Icon::Calendar, name)
            .box_size(IconButtonSize::Small)
            .focusable(&self.button)
            .popup(Popup::Dialog)
            .expanded(self.slot.is_open())
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle(window, cx)));
        div()
            .id("date-picker")
            .relative()
            .w_full()
            .child(self.editor.clone())
            .child(
                // Over the editor's end room, as a text field's button sits; it takes the
                // pointer, so a press on it never reaches the text behind.
                div()
                    .absolute()
                    .top_0()
                    .right(theme.space.s1)
                    .h(theme.size.control)
                    .flex()
                    .items_center()
                    .occlude()
                    .child(button),
            )
            .child(self.trigger.track())
            .children(self.slot.render())
    }
}
