//! The time field (docs/04 §9.3 *Date and time picker*, "Time field"): hour and minute
//! segments (and AM or PM on a 12-hour clock) in a text field's box, `body`, tabular. One Tab
//! stop: ← → move between segments, ↑ ↓ step the selected one (wrapping, no carry), digits
//! type into it two at a time and move on once no further digit fits, the first letter of AM
//! or PM sets the period, Backspace or Delete reset the segment. The selected segment shows
//! in `text-selection` while the field has focus.
//!
//! Screen readers hear a time input named by its label, its value the time as the locale writes
//! it, and inside it the segments as spin buttons with their values and ranges; the selected
//! one is the field's active descendant. Its editing rules are gpui-base's `SegmentEditor`
//! (`vendored/time_segments.rs`); unlike gpui-base, Tab leaves the field (docs/04 §11.2: one
//! Tab stop, arrows inside).

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::day::Time;
use super::locale::{DateLocale, HourCycle, date_locale};
use crate::press::Press;
use crate::text_editor::field_layers;
use crate::traits::Disableable as _;
use crate::vendored::time_segments::{SegmentEditor, TimeSegment};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What the time field tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeFieldEvent {
    /// The time was changed from the keyboard.
    Changed(Time),
}

/// A time of day, edited a segment at a time. Make it with `cx.new` and [`TimeField::new`].
pub struct TimeField {
    label: SharedString,
    editor: SegmentEditor,
    focus: FocusHandle,
    /// Its own clock, where it isn't the locale's.
    clock: Option<HourCycle>,
    disabled: bool,
}

impl EventEmitter<TimeFieldEvent> for TimeField {}

impl Focusable for TimeField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TimeField {
    /// A time field named `label` ("Start time") showing `time`, on the locale's clock.
    pub fn new(label: impl Into<SharedString>, time: Time, cx: &mut Context<Self>) -> Self {
        let cycle = date_locale(cx).hour_cycle;
        Self {
            label: label.into(),
            editor: SegmentEditor::new(time, cycle),
            focus: cx.focus_handle().tab_stop(true),
            clock: None,
            disabled: false,
        }
    }

    /// Counts the hours on `clock`, whatever the locale's (a 24-hour field in a 12-hour
    /// locale, the Gallery's samples).
    #[must_use]
    pub fn clock(mut self, clock: HourCycle) -> Self {
        self.clock = Some(clock);
        self.editor.set_hour_cycle(clock);
        self
    }

    #[must_use]
    pub const fn time(&self) -> Time {
        self.editor.time()
    }

    /// Shows `time` without telling the owner (the value the owner keeps).
    pub fn set_time(&mut self, time: Time, cx: &mut Context<Self>) {
        if self.editor.set_time(time) {
            cx.notify();
        }
    }

    /// Takes no input (what it belongs to is off): greyed, out of the Tab order, heard as
    /// disabled.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    #[must_use]
    pub const fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The selected segment: 0 for the hour, then the minute, then AM or PM.
    #[must_use]
    pub fn selected(&self) -> usize {
        let segment = self.editor.segment();
        self.editor
            .segments()
            .iter()
            .position(|s| *s == segment)
            .unwrap_or(0)
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let m = keystroke.modifiers;
        if self.disabled || m.control || m.alt || m.platform || m.function {
            return;
        }
        let before = self.editor.time();
        match keystroke.key.as_str() {
            "up" => {
                self.editor.step(1);
            }
            "down" => {
                self.editor.step(-1);
            }
            "left" => {
                self.editor.move_segment(-1);
            }
            "right" => {
                self.editor.move_segment(1);
            }
            "backspace" | "delete" => {
                self.editor.clear_segment();
            }
            key => {
                let locale = date_locale(cx).clone();
                if !self.typed(key, &locale) {
                    return;
                }
            }
        }
        cx.stop_propagation();
        let after = self.editor.time();
        if after != before {
            cx.emit(TimeFieldEvent::Changed(after));
        }
        cx.notify();
    }

    /// A digit, or the first letter of AM or PM: whether it was the field's.
    fn typed(&mut self, key: &str, locale: &DateLocale) -> bool {
        let mut chars = key.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return false;
        };
        if let Some(digit) = c.to_digit(10) {
            self.editor.input_digit(u8::try_from(digit).unwrap_or(0));
            return true;
        }
        let starts = |word: &SharedString| {
            word.chars()
                .next()
                .is_some_and(|w| w.to_lowercase().eq(c.to_lowercase()))
        };
        if starts(&locale.am) {
            self.editor.input_period(false);
            true
        } else if starts(&locale.pm) {
            self.editor.input_period(true);
            true
        } else {
            false
        }
    }

    /// A segment's text, its name for screen readers and its range.
    fn segment_parts(&self, segment: TimeSegment, locale: &DateLocale) -> Segment {
        let value = self.editor.value(segment);
        let (min, max) = self.editor.bounds(segment);
        match segment {
            TimeSegment::Hour => Segment {
                text: format!("{value:02}").into(),
                name: "Hour",
                value,
                range: (min, max),
            },
            TimeSegment::Minute => Segment {
                text: format!("{value:02}").into(),
                name: "Minute",
                value,
                range: (min, max),
            },
            TimeSegment::Period => Segment {
                text: if value == 0 {
                    locale.am.clone()
                } else {
                    locale.pm.clone()
                },
                name: "AM or PM",
                value,
                range: (min, max),
            },
        }
    }

    /// One segment: its text, `text-selection` behind it while it is selected and the field
    /// has focus, a spin button for screen readers. A press selects it.
    fn segment(&self, ix: usize, part: Segment, at: Shown, cx: &mut Context<Self>) -> AnyElement {
        let theme: &Theme = cx.theme();
        let selected = at.focused && ix == at.selected;
        let fill = theme.colors.text_selection;
        let pick = self.editor.segments().get(ix).copied();
        let off = self.disabled;
        div()
            .id(("time-segment", ix))
            .role(Role::SpinButton)
            .aria_label(part.name)
            .aria_value(part.text.clone())
            .aria_numeric_value(f64::from(part.value))
            .aria_min_numeric_value(f64::from(part.range.0))
            .aria_max_numeric_value(f64::from(part.range.1))
            .px(theme.space.s0_5)
            .rounded(theme.radius.xs)
            .when(selected, |el| el.bg(fill).aria_active_descendant())
            .when(!off, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        if let Some(segment) = pick {
                            this.editor.select_segment(segment);
                        }
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }),
                )
            })
            .child(part.text)
            .into_any_element()
    }
}

/// A segment as drawn and heard.
struct Segment {
    text: SharedString,
    name: &'static str,
    value: u8,
    range: (u8, u8),
}

/// What every segment of a frame shares.
#[derive(Clone, Copy)]
struct Shown {
    focused: bool,
    selected: usize,
}

impl Render for TimeField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let mut locale = date_locale(cx).clone();
        let clock = self.clock.unwrap_or(locale.hour_cycle);
        // Written and heard on the field's own clock.
        locale.hour_cycle = clock;
        if self.editor.hour_cycle() != clock {
            self.editor.set_hour_cycle(clock);
        }
        let label = self.label.clone();
        crate::focus::name_with(&self.focus, || format!("time:{label}"), cx);
        let at = Shown {
            focused: self.focus.is_focused(window),
            selected: self.selected(),
        };
        let segments: Vec<TimeSegment> = self.editor.segments().to_vec();
        let mut children = Vec::with_capacity(segments.len() * 2);
        for (ix, segment) in segments.into_iter().enumerate() {
            match segment {
                TimeSegment::Minute => children.push(div().child(":").into_any_element()),
                TimeSegment::Period => children.push(div().w(theme.space.s1).into_any_element()),
                TimeSegment::Hour => {}
            }
            let part = self.segment_parts(segment, &locale);
            children.push(self.segment(ix, part, at, cx));
        }
        let layers = field_layers(&theme, false, false);
        let el = div()
            .id("time-field")
            .role(Role::TimeInput)
            .aria_label(self.label.clone())
            .aria_value(SharedString::from(locale.time(self.editor.time())))
            .flex()
            .flex_none()
            .items_center()
            .h(theme.size.control)
            .px(theme.space.s3)
            .rounded(theme.radius.sm)
            .border(theme.line.control)
            .type_style(&theme.text.body.tabular())
            .on_key_down(cx.listener(Self::on_key))
            .children(children);
        Press::default()
            .focusable(&self.focus)
            .disabled(self.disabled)
            .wire_field(el, Some(&layers), window, cx)
    }
}
