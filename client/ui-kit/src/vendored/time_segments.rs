// Adapted from gpui-base 0.13.0, `src/time_field.rs` (`TimeSegment` and `SegmentEditor`, the
// time field's editing rules), Copyright 2024 - 2026 Longbridge, Apache-2.0 (see
// `LICENSE-APACHE` and `NOTICE`).
// Changed for Kizuna: the kit's own `Time` (hours and minutes) in place of jiff's
// `civil::Time`; minutes are the finest unit, so `TimePrecision` and the seconds segment were not
// copied; the hour cycle is the locale's (`calendar::HourCycle`); a segment's text and its
// AM/PM words come from the caller (the locale), not hard-coded "AM"/"PM"; no key bindings or
// actions (the kit's `TimeField` view reads the keys).

use crate::calendar::{HourCycle, Time};

/// One editable part of a time field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeSegment {
    Hour,
    Minute,
    /// AM or PM, on a 12-hour clock.
    Period,
}

/// The editing rules of a time field, kept apart from focus so they are tested without a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentEditor {
    time: Time,
    hour_cycle: HourCycle,
    segment: TimeSegment,
    /// The first digit typed into the selected segment, awaiting a second.
    pending_digit: Option<u8>,
}

impl SegmentEditor {
    #[must_use]
    pub const fn new(time: Time, hour_cycle: HourCycle) -> Self {
        Self {
            time,
            hour_cycle,
            segment: TimeSegment::Hour,
            pending_digit: None,
        }
    }

    #[must_use]
    pub const fn time(&self) -> Time {
        self.time
    }

    #[must_use]
    pub const fn segment(&self) -> TimeSegment {
        self.segment
    }

    #[must_use]
    pub const fn hour_cycle(&self) -> HourCycle {
        self.hour_cycle
    }

    /// The segments shown, in reading order.
    #[must_use]
    pub const fn segments(&self) -> &'static [TimeSegment] {
        match self.hour_cycle {
            HourCycle::H23 => &[TimeSegment::Hour, TimeSegment::Minute],
            HourCycle::H12 => &[TimeSegment::Hour, TimeSegment::Minute, TimeSegment::Period],
        }
    }

    /// The smallest and largest value a segment shows.
    #[must_use]
    pub const fn bounds(&self, segment: TimeSegment) -> (u8, u8) {
        match (segment, self.hour_cycle) {
            (TimeSegment::Hour, HourCycle::H23) => (0, 23),
            (TimeSegment::Hour, HourCycle::H12) => (1, 12),
            (TimeSegment::Minute, _) => (0, 59),
            (TimeSegment::Period, _) => (0, 1),
        }
    }

    /// The value a segment shows: the hour on the field's clock; the period 0 for AM, 1 for PM.
    #[must_use]
    pub const fn value(&self, segment: TimeSegment) -> u8 {
        let hour = self.time.hour();
        match (segment, self.hour_cycle) {
            (TimeSegment::Hour, HourCycle::H23) => hour,
            (TimeSegment::Hour, HourCycle::H12) => (hour + 11) % 12 + 1,
            (TimeSegment::Minute, _) => self.time.minute(),
            (TimeSegment::Period, _) => hour / 12,
        }
    }

    /// The time with `segment` showing `value`.
    #[must_use]
    pub fn with_value(&self, segment: TimeSegment, value: u8) -> Time {
        let (hour, minute) = (self.time.hour(), self.time.minute());
        let next = match (segment, self.hour_cycle) {
            (TimeSegment::Hour, HourCycle::H23) => Time::new(value, minute),
            // 12 AM is midnight and 12 PM is noon.
            (TimeSegment::Hour, HourCycle::H12) => Time::new(value % 12 + hour / 12 * 12, minute),
            (TimeSegment::Period, _) => Time::new(hour % 12 + value * 12, minute),
            (TimeSegment::Minute, _) => Time::new(hour, value),
        };
        next.unwrap_or(self.time)
    }

    /// Takes `time` from the owner. Returns whether it changed; an echo of the same time keeps
    /// a half-typed segment.
    pub fn set_time(&mut self, time: Time) -> bool {
        if self.time == time {
            return false;
        }
        self.time = time;
        self.pending_digit = None;
        true
    }

    pub fn set_hour_cycle(&mut self, hour_cycle: HourCycle) {
        self.hour_cycle = hour_cycle;
        if !self.segments().contains(&self.segment) {
            self.segment = TimeSegment::Hour;
        }
        self.pending_digit = None;
    }

    pub fn select_segment(&mut self, segment: TimeSegment) -> bool {
        if !self.segments().contains(&segment) {
            return false;
        }
        self.segment = segment;
        self.pending_digit = None;
        true
    }

    /// Selects the segment `offset` away; `false` past either end.
    pub fn move_segment(&mut self, offset: isize) -> bool {
        let segments = self.segments();
        let ix = segments
            .iter()
            .position(|s| *s == self.segment)
            .unwrap_or(0);
        let Some(next) = ix
            .checked_add_signed(offset)
            .and_then(|ix| segments.get(ix))
        else {
            return false;
        };
        self.select_segment(*next)
    }

    /// Steps the selected segment by `delta`, wrapping inside it (no carry into the hour).
    pub fn step(&mut self, delta: i32) -> bool {
        self.pending_digit = None;
        let (min, max) = self.bounds(self.segment);
        let span = i32::from(max - min) + 1;
        let value = (i32::from(self.value(self.segment)) - i32::from(min) + delta).rem_euclid(span);
        self.replace_segment(u8::try_from(value).unwrap_or(0) + min)
    }

    /// Types a digit: a two-digit buffer that moves on to the next segment once no further digit
    /// could fit.
    pub fn input_digit(&mut self, digit: u8) -> bool {
        if self.segment == TimeSegment::Period || digit > 9 {
            return false;
        }
        let (min, max) = self.bounds(self.segment);
        let (value, complete) = match self.pending_digit.take() {
            Some(first) if (min..=max).contains(&(first * 10 + digit)) => {
                (first * 10 + digit, true)
            }
            // The two digits can't make a value, so the new digit starts over.
            _ => (digit, u16::from(digit) * 10 > u16::from(max)),
        };
        if !complete {
            self.pending_digit = Some(digit);
        }
        let changed = self.replace_segment(value);
        if complete {
            self.move_segment(1);
        }
        changed
    }

    /// Types `a` or `p` into the period segment.
    pub fn input_period(&mut self, pm: bool) -> bool {
        if self.segment != TimeSegment::Period {
            return false;
        }
        self.replace_segment(u8::from(pm))
    }

    /// The selected segment back to its first value: zero, or 12 and AM on a 12-hour clock.
    pub fn clear_segment(&mut self) -> bool {
        self.pending_digit = None;
        self.replace_segment(0)
    }

    fn replace_segment(&mut self, value: u8) -> bool {
        let time = self.with_value(self.segment, value);
        let changed = time != self.time;
        self.time = time;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u8, minute: u8) -> Time {
        Time::new(hour, minute).expect("a time")
    }

    #[test]
    fn digits_fill_a_segment_and_move_on() {
        let mut e = SegmentEditor::new(Time::MIDNIGHT, HourCycle::H23);
        assert!(e.input_digit(9));
        assert_eq!(e.time(), at(9, 0));
        assert_eq!(
            e.segment(),
            TimeSegment::Minute,
            "no second digit fits after 9"
        );
        e.input_digit(3);
        assert_eq!(
            e.segment(),
            TimeSegment::Minute,
            "3 waits for a second digit"
        );
        e.input_digit(5);
        assert_eq!(e.time(), at(9, 35));
        assert!(!e.move_segment(1), "no segment after the minutes");
        e.select_segment(TimeSegment::Hour);
        e.input_digit(2);
        e.input_digit(7);
        assert_eq!(e.time(), at(7, 35), "27 isn't an hour, so 7 starts over");
    }

    #[test]
    fn steps_wrap_inside_a_segment_and_twelve_hours_keep_their_half() {
        let mut e = SegmentEditor::new(at(23, 59), HourCycle::H23);
        e.select_segment(TimeSegment::Minute);
        e.step(1);
        assert_eq!(e.time(), at(23, 0), "no carry into the hour");
        let mut e = SegmentEditor::new(at(0, 30), HourCycle::H12);
        assert_eq!(e.value(TimeSegment::Hour), 12, "midnight is 12 AM");
        e.step(1);
        assert_eq!(e.time(), at(1, 30));
        e.select_segment(TimeSegment::Period);
        assert!(e.input_period(true));
        assert_eq!(e.time(), at(13, 30));
        e.select_segment(TimeSegment::Hour);
        e.clear_segment();
        assert_eq!(
            e.time(),
            at(12, 30),
            "a cleared hour on the PM side is noon"
        );
        e.set_hour_cycle(HourCycle::H23);
        assert_eq!(e.segments().len(), 2);
    }
}
