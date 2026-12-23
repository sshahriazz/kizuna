//! The people picker (docs/04 §9.11 "new DM or group DM picker"; owner D8: one picker for a new
//! message, a group's people and a private channel's): the field, the people chosen as removable
//! chips, a status line, and the people found as a list box's options.
//!
//! **Keys.** Focus stays in the field. ↑ ↓ move the keyboard's place among the people found (the
//! list's current option, which screen readers follow and which stays in view); Backspace in
//! the empty field drops the last chosen. Each chip is a Tab stop that drops its person, and
//! focus goes back to the field. Enter is the owner's (the field's `Submit`).
//!
//! It holds nothing: the owner keeps who is chosen and found, and hears what was asked for
//! ([`PickerAct`]).

pub(crate) mod preview;

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};

use crate::ActiveTheme as _;
use crate::avatar::{AvatarSize, Ground, Person, avatar};
use crate::chip::removable_chip;
use crate::form::{FormField, TextField};
use crate::list_item::{RowKind, RowRole, list_item};
use crate::press::{Politeness, live};
use crate::status::inline_error;
use crate::text::muted;
use crate::text_editor::{Backspace, MoveDown, MoveUp};
use crate::traits::{Clickable as _, Selectable as _};

/// What the person asked of the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerAct {
    /// Choose (or drop) the person found at this place: a press on their option.
    Choose(usize),
    /// Drop the person chosen at this place: their chip, or Backspace in the empty field (the
    /// last one).
    Drop(usize),
    /// Move the keyboard's place among the people found by this many rows.
    Move(isize),
}

/// What an act does.
pub type OnPicker = Rc<dyn Fn(PickerAct, &mut Window, &mut App)>;

/// Someone the search found.
#[derive(Debug, Clone)]
pub struct Found {
    pub person: Person,
    pub chosen: bool,
}

/// The picker. Build it with [`people_picker`].
#[derive(IntoElement)]
pub struct PeoplePicker {
    id: SharedString,
    field: Entity<TextField>,
    chosen: Vec<Person>,
    problems: Vec<SharedString>,
    found: Vec<Found>,
    current: Option<usize>,
    list: SharedString,
    status: Option<SharedString>,
    locked: bool,
    on: Option<OnPicker>,
}

/// A picker over `field` (the owner's, a [`TextField::filter`]), its people named `list` for
/// screen readers ("People"), element `id`.
#[must_use]
pub fn people_picker(
    id: impl Into<SharedString>,
    list: impl Into<SharedString>,
    field: &Entity<TextField>,
) -> PeoplePicker {
    PeoplePicker {
        id: id.into(),
        field: field.clone(),
        chosen: Vec::new(),
        problems: Vec::new(),
        found: Vec::new(),
        current: None,
        list: list.into(),
        status: None,
        locked: false,
        on: None,
    }
}

impl PeoplePicker {
    /// Those chosen, in the order chosen.
    #[must_use]
    pub fn chosen(mut self, people: Vec<Person>) -> Self {
        self.chosen = people;
        self
    }

    /// The people found, `current` the keyboard's place among them.
    #[must_use]
    pub fn found(mut self, people: Vec<Found>, current: Option<usize>) -> Self {
        self.found = people;
        self.current = current;
        self
    }

    /// The line under the chips, said politely: "Searching…", "No one found".
    #[must_use]
    pub fn status(mut self, status: Option<impl Into<SharedString>>) -> Self {
        self.status = status.map(Into::into);
        self
    }

    /// Why some of those chosen couldn't be added, a line each; said at once.
    #[must_use]
    pub fn problems(mut self, problems: Vec<SharedString>) -> Self {
        self.problems = problems;
        self
    }

    /// What was asked for is on its way: nothing changes meanwhile (the chips are disabled, and
    /// the people found can't be chosen).
    #[must_use]
    pub const fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// What an act does.
    #[must_use]
    pub fn on_act(mut self, on: impl Fn(PickerAct, &mut Window, &mut App) + 'static) -> Self {
        self.on = Some(Rc::new(on));
        self
    }
}

/// `field`'s text.
fn text_of(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

/// Focus to `field`.
fn focus_field(field: &Entity<TextField>, window: &mut Window, cx: &mut App) {
    let focus = field.read(cx).editor().read(cx).focus_handle().clone();
    window.focus(&focus, cx);
}

/// Where the list scrolled to, and the keyboard's place it last followed.
#[derive(Default)]
struct Reveal {
    scroll: ScrollHandle,
    at: Option<usize>,
}

impl RenderOnce for PeoplePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let s = &theme.space;
        let part = |name: &str| ElementId::Name(format!("{}-{name}", self.id).into());
        let on: OnPicker = self.on.clone().unwrap_or_else(|| Rc::new(|_, _, _| {}));
        // The keyboard's place stays in view as it moves.
        let reveal = window.use_keyed_state(part("reveal"), cx, |_, _| Reveal::default());
        let scroll = reveal.update(cx, |r, _| {
            if r.at != self.current {
                r.at = self.current;
                if let Some(at) = self.current {
                    r.scroll.scroll_to_item(at);
                }
            }
            r.scroll.clone()
        });
        let count = self.chosen.len();
        let chips: Vec<AnyElement> = self
            .chosen
            .iter()
            .enumerate()
            .map(|(i, person)| {
                let id = part(&format!("chosen-{}", person.id()));
                let focus = window
                    .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true));
                let focus = focus.read(cx).clone();
                let (on, field) = (Rc::clone(&on), self.field.clone());
                let chip = removable_chip(id, person.name().clone())
                    .face(person)
                    .focusable(&focus)
                    .on_click(move |_, window, cx| {
                        on(PickerAct::Drop(i), window, cx);
                        focus_field(&field, window, cx);
                    });
                crate::traits::Disableable::disabled(chip, self.locked).into_any_element()
            })
            .collect();
        let size = self.found.len();
        let locked = self.locked;
        let options: Vec<AnyElement> = self
            .found
            .iter()
            .enumerate()
            .map(|(i, found)| {
                let on = Rc::clone(&on);
                let face = avatar(("face", i), &found.person)
                    .avatar_size(AvatarSize::S20)
                    .on(Ground::Overlay)
                    .in_row()
                    .decorative();
                list_item(
                    part(&format!("person-{}", found.person.id())),
                    found.person.name().clone(),
                )
                .kind(RowKind::Menu)
                .role(RowRole::Option)
                .leading(face)
                .selected(found.chosen)
                .current(self.current == Some(i))
                .on_click(move |_, window, cx| {
                    if !locked {
                        on(PickerAct::Choose(i), window, cx);
                    }
                })
                .into_any_element()
            })
            .collect();
        let status = self.status.map(|status| {
            live(
                div()
                    .id(part("status"))
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .child(muted(status)),
                Politeness::Polite,
            )
        });
        let problems = self
            .problems
            .into_iter()
            .enumerate()
            .map(|(i, why)| inline_error(part(&format!("problem-{i}")), why));
        let (up, down, last) = (Rc::clone(&on), Rc::clone(&on), on);
        let field = self.field.clone();
        div()
            .id(ElementId::Name(self.id.clone()))
            .flex()
            .flex_col()
            .gap(s.s3)
            .on_action(move |_: &MoveDown, window, cx| down(PickerAct::Move(1), window, cx))
            .on_action(move |_: &MoveUp, window, cx| up(PickerAct::Move(-1), window, cx))
            // The editor binds Backspace: this catches its action on the way down, in the empty
            // field only; otherwise it goes on to the editor.
            .capture_action(move |_: &Backspace, window, cx| {
                if count > 0 && !locked && text_of(&field, cx).is_empty() {
                    cx.stop_propagation();
                    last(PickerAct::Drop(count - 1), window, cx);
                }
            })
            .child(FormField::text(part("field"), &self.field))
            .when(!chips.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(s.s2).children(chips))
            })
            .children(problems)
            .children(status)
            .when(size > 0, |d| {
                d.child(
                    div()
                        .id(part("people"))
                        .role(Role::ListBox)
                        .aria_label(self.list)
                        .w_full()
                        .child(crate::menu::panel::rows(
                            part("rows"),
                            options,
                            crate::menu::panel::rows_height(&theme),
                            &scroll,
                        )),
                )
            })
    }
}
