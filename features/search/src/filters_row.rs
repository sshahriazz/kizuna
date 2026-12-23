//! The search overlay's filter chips and what they open (docs/04 §9.9 "Search overlay"). The
//! chips show what the field's words say ([`ChipsModel`]), and picking writes them there.
//!
//! - **From, In** open a picker in a popover ([`FilterPicker`]).
//! - **Date** opens a menu: any time, today, this week, this month, and after or before a day,
//!   which open a calendar in a popover.
//! - **Has a link, a file, an image** turn on and off.
//! - **Mentions me** is coming soon: the server has no such filter yet.
//! - **More filters** is a menu of the rest: from me, pinned, and Clear filters.

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div,
};
use kizuna_client_view::search::{
    ChipState, ChipsArgs, ChipsModel, DateRange, Filter, filters, words,
};
use kizuna_session::{Feed, Session};
use kizuna_ui_kit::button::{Popup, icon_button};
use kizuna_ui_kit::calendar::{Calendar, CalendarEvent, Day};
use kizuna_ui_kit::chip::{filter_chip, picker_chip};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, Menu, MenuEntry};
use kizuna_ui_kit::overlay::{Kind, Popover, Side, Slot, TriggerBounds};
use kizuna_ui_kit::prelude::*;

use crate::clock::Clock;
use crate::filter_picker::{FilterPicker, FilterPickerEvent, named};
use crate::search_view::SearchView;

/// Which end of the dates a calendar picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    After,
    Before,
}

/// The chips' state: what they show, their Tab stops, and what is open.
pub(crate) struct FiltersRow {
    feed: Feed<ChipsModel>,
    /// Each chip's Tab stop and place, in [`Filter::CHIPS`]' order; then More filters'.
    stops: Vec<(FocusHandle, TriggerBounds)>,
    popover: Slot<Popover>,
    menu: Slot<Menu>,
    /// Whose popover or menu is open (`None`: More filters').
    opener: Option<Filter>,
    picker: Option<Entity<FilterPicker>>,
}

impl FiltersRow {
    /// The chips for an empty field; focus goes to `field` if what opened a popover is gone.
    pub fn new(
        session: &Entity<Session>,
        clock: &Clock,
        field: &FocusHandle,
        cx: &mut Context<SearchView>,
    ) -> Self {
        let args = ChipsArgs {
            text: String::new(),
            now: clock.minute(),
            calendar: Arc::clone(clock.calendar()),
        };
        Self {
            feed: Feed::new(session, args, |v: &mut SearchView| &mut v.filters.feed, cx),
            stops: (0..=Filter::CHIPS.len())
                .map(|_| (cx.focus_handle().tab_stop(true), TriggerBounds::new()))
                .collect(),
            popover: Slot::new(field),
            menu: Slot::new(field),
            opener: None,
            picker: None,
        }
    }

    /// Whether `opener`'s popover or menu is open.
    fn is_open(&self, opener: Option<Filter>) -> bool {
        self.opener == opener && (self.popover.is_open() || self.menu.is_open())
    }
}

/// A filter's glyph (§9.9).
const fn glyph(filter: Filter) -> Icon {
    match filter {
        Filter::From => Icon::User,
        Filter::In => Icon::Hash,
        Filter::Date => Icon::Calendar,
        Filter::HasLink => Icon::Link,
        Filter::HasFile => Icon::Paperclip,
        Filter::HasImage => Icon::Photo,
        Filter::HasPin => Icon::Pin,
        Filter::MentionsMe => Icon::At,
    }
}

impl SearchView {
    /// The picker open over the chips (tests).
    #[must_use]
    pub fn picker(&self) -> Option<&Entity<FilterPicker>> {
        self.filters
            .picker
            .as_ref()
            .filter(|_| self.filters.popover.is_open())
    }

    /// The chips follow the field's words.
    pub(crate) fn show_chips(&mut self, cx: &mut Context<Self>) {
        let args = ChipsArgs {
            text: self.search.text().to_owned(),
            now: Clock::current(cx).minute(),
            calendar: Arc::clone(Clock::current(cx).calendar()),
        };
        self.filters
            .feed
            .set_args(args, |v: &mut Self| &mut v.filters.feed, cx);
    }

    /// Every filter's word goes from the field.
    pub(crate) fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = filters::cleared(self.search.text());
        self.say_and_search(&text, window, cx);
    }

    /// A Has filter pressed: its word added to the field, or taken away.
    fn toggle(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        let text = filters::toggled(self.search.text(), filter);
        self.say_and_search(&text, window, cx);
    }

    /// `filter`'s place among the chips (More filters' is the last).
    fn stop(&self, filter: Option<Filter>) -> &(FocusHandle, TriggerBounds) {
        let at = filter
            .and_then(|f| Filter::CHIPS.iter().position(|c| *c == f))
            .unwrap_or(Filter::CHIPS.len());
        &self.filters.stops[at]
    }

    /// Opens what `filter`'s chip opens, or closes it if it is open.
    fn press(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.filters.is_open(Some(filter));
        self.filters.popover.close(window, cx);
        self.filters.menu.close(window, cx);
        if !open {
            match filter {
                Filter::Date => self.open_dates(window, cx),
                _ => self.open_picker(filter, window, cx),
            }
        }
        cx.notify();
    }

    /// Opens the From or In picker under its chip.
    fn open_picker(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        let (session, workspace) = (self.session.clone(), self.workspace);
        let text = self.search.text().to_owned();
        let picker = cx.new(|cx| FilterPicker::new(session, filter, text, workspace, window, cx));
        let first = picker.read(cx).field_focus(cx);
        let picked = cx.subscribe_in(
            &picker,
            window,
            move |view: &mut Self, _, event: &FilterPickerEvent, window, cx| {
                let FilterPickerEvent::Picked(said) = event;
                let said: Vec<String> = Some(said.clone())
                    .filter(|s| !s.is_empty())
                    .into_iter()
                    .collect();
                view.filters.popover.close(window, cx);
                let text = filters::with(view.search.text(), filter, &said);
                view.say_and_search(&text, window, cx);
            },
        );
        self.filters.picker = Some(picker.clone());
        self.open_popover(filter, named(filter).0, picker, &first, window, cx);
        self.filters.popover.keep(picked);
    }

    /// Opens `content` in a popover named `name` under `filter`'s chip, focus on `first`.
    fn open_popover(
        &mut self,
        filter: Filter,
        name: &'static str,
        content: impl Into<gpui::AnyView>,
        first: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let content = content.into();
        let trigger = self.stop(Some(filter)).1.get();
        self.filters.opener = Some(filter);
        self.filters.popover.open(
            Kind::Popover,
            |v: &mut Self| &mut v.filters.popover,
            move |_, cx| {
                let draw = move |_: &mut Window, _: &mut App| content.clone().into_any_element();
                Popover::new(name, trigger, Side::Below, draw, cx).focus_first(first)
            },
            window,
            cx,
        );
    }

    /// Opens `entries` in a menu named `name` under `opener`'s chip.
    fn open_menu(
        &mut self,
        opener: Option<Filter>,
        name: &'static str,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = menu::below(self.stop(opener).1.get());
        self.filters.opener = opener;
        self.filters.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.filters.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx),
            window,
            cx,
        );
    }

    /// What the field says about when.
    fn dates(&self, cx: &App) -> DateRange {
        let clock = Clock::current(cx);
        DateRange::of(self.search.text(), clock.minute(), clock.calendar())
    }

    fn set_dates(&mut self, range: DateRange, window: &mut Window, cx: &mut Context<Self>) {
        let clock = Clock::current(cx);
        let text = range.set_in(self.search.text(), clock.minute(), clock.calendar());
        self.say_and_search(&text, window, cx);
    }

    /// The Date menu: the presets, then a day to pick.
    fn open_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.dates(cx);
        let this = cx.weak_entity();
        let clock = Clock::current(cx);
        let mut entries: Vec<MenuEntry> = DateRange::PRESETS
            .into_iter()
            .map(|range| {
                let label = range.label(clock.minute(), clock.calendar());
                let this = this.clone();
                menu::item(label.clone(), label)
                    .chosen(range == now)
                    .on_choose(move |window, cx| {
                        let _ = this.update(cx, |v, cx| v.set_dates(range, window, cx));
                    })
                    .entry()
            })
            .collect();
        let (after, before) = now.days();
        entries.push(menu::separator());
        for (end, label, on) in [
            (End::After, words::AFTER_A_DAY, after.is_some()),
            (End::Before, words::BEFORE_A_DAY, before.is_some()),
        ] {
            let this = this.clone();
            entries.push(
                menu::item(label, label)
                    .chosen(on)
                    .on_choose(move |window, cx| {
                        let _ = this.update(cx, |v, cx| v.open_calendar(end, window, cx));
                    })
                    .entry(),
            );
        }
        self.open_menu(Some(Filter::Date), words::DATE, entries, window, cx);
    }

    /// The calendar that picks one end of the dates, under the Date chip.
    fn open_calendar(&mut self, end: End, window: &mut Window, cx: &mut Context<Self>) {
        self.filters.menu.close(window, cx);
        let clock = Clock::current(cx);
        let today = Day::from_days(clock.calendar().day(clock.now_ms()));
        let (after, before) = self.dates(cx).days();
        let (name, chosen) = match end {
            End::After => (words::AFTER_A_DAY, after),
            End::Before => (words::BEFORE_A_DAY, before),
        };
        let calendar = cx.new(|cx| {
            let mut calendar = Calendar::new(name, today, cx);
            calendar.set_chosen(chosen.map(Day::from_days), cx);
            calendar
        });
        let picked = cx.subscribe_in(
            &calendar,
            window,
            move |view: &mut Self, _, event: &CalendarEvent, window, cx| {
                let CalendarEvent::Picked(day) = *event;
                view.filters.popover.close(window, cx);
                let now = view.dates(cx);
                let range = match end {
                    End::After => now.after(day.to_days()),
                    End::Before => now.before(day.to_days()),
                };
                view.set_dates(range, window, cx);
            },
        );
        let grid = calendar.read(cx).grid_focus().clone();
        self.open_popover(Filter::Date, name, calendar, &grid, window, cx);
        self.filters.popover.keep(picked);
    }

    /// The menu of the rest.
    fn open_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.filters.is_open(None);
        self.filters.popover.close(window, cx);
        self.filters.menu.close(window, cx);
        if was_open {
            return;
        }
        let this = cx.weak_entity();
        let text = self.search.text();
        let mine = filters::values(text, Filter::From)
            .iter()
            .any(|v| v.trim_start_matches('@').eq_ignore_ascii_case("me"));
        let said = |change: fn(&str) -> String| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |v, cx| {
                    let text = change(v.search.text());
                    v.say_and_search(&text, window, cx);
                });
            }
        };
        let from_me = if mine {
            said(|text| filters::with(text, Filter::From, &[]))
        } else {
            said(|text| filters::with(text, Filter::From, &["from:me".to_owned()]))
        };
        let entries = vec![
            menu::item("filter-from-me", words::FROM_ME)
                .icon(Icon::User)
                .checked(mine)
                .on_choose(from_me)
                .entry(),
            menu::item("filter-pinned", words::HAS_PIN)
                .icon(Icon::Pin)
                .checked(self.search.is_on(Filter::HasPin))
                .on_choose(said(|text| filters::toggled(text, Filter::HasPin)))
                .entry(),
            menu::separator(),
            menu::item("filter-clear", words::CLEAR_FILTERS)
                .icon(Icon::X)
                .disabled(!filters::any_on(text))
                .on_choose(said(filters::cleared))
                .entry(),
        ];
        self.open_menu(None, words::MORE_FILTERS, entries, window, cx);
        cx.notify();
    }

    fn chip(&self, at: usize, state: &ChipState, cx: &Context<Self>) -> AnyElement {
        let filter = state.filter;
        let (focus, place) = &self.filters.stops[at];
        let id = ("search-filter", at);
        let Some(unset) = filter.unset() else {
            let this = cx.weak_entity();
            let chip = filter_chip(id, filter.label())
                .icon(glyph(filter))
                .toggle_state(state.on)
                .focusable(focus)
                .disabled(filter.coming_soon().is_some())
                .on_toggle(move |_, window, cx| {
                    let _ = this.update(cx, |v, cx| v.toggle(filter, window, cx));
                });
            return match filter.coming_soon() {
                Some(soon) => chip.reason(soon).into_any_element(),
                None => chip.into_any_element(),
            };
        };
        let popup = match filter {
            Filter::Date => Popup::Menu,
            _ => Popup::Dialog,
        };
        div()
            .relative()
            .child(
                picker_chip(id, filter.label())
                    .icon(glyph(filter))
                    .value(state.value.clone())
                    .unset(unset)
                    .popup(popup, self.filters.is_open(Some(filter)))
                    .focusable(focus)
                    .on_click(
                        cx.listener(move |v: &mut Self, _, window, cx| v.press(filter, window, cx)),
                    ),
            )
            .child(place.track())
            .into_any_element()
    }

    /// The row of chips, then More filters, and what is open under them.
    pub(crate) fn filters(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips: Vec<AnyElement> = self
            .filters
            .feed
            .model()
            .chips
            .iter()
            .enumerate()
            .map(|(at, state)| self.chip(at, state, cx))
            .collect();
        let (focus, place) = self.stop(None);
        let more = div()
            .relative()
            .child(
                icon_button("search-more-filters", Icon::Filter, words::MORE_FILTERS)
                    .focusable(focus)
                    .popup(Popup::Menu)
                    .expanded(self.filters.is_open(None))
                    .on_click(cx.listener(|v: &mut Self, _, window, cx| v.open_more(window, cx))),
            )
            .child(place.track());
        div()
            .id("search-filters")
            .role(Role::Group)
            .aria_label(SharedString::new_static(words::FILTERS))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.s2)
            .children(chips)
            .child(more)
            .children(self.filters.popover.render())
            .children(self.filters.menu.render())
    }
}
