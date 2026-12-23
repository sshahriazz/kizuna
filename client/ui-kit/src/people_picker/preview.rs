//! The Gallery page of the people picker: a live one, one while a search is on its way, and one
//! some of whose people were refused.

use gpui::{
    AnyElement, App, AppContext as _, Entity, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Window, div,
};

use super::{Found, PeoplePicker, PickerAct, people_picker};
use crate::ActiveTheme as _;
use crate::avatar::Person;
use crate::avatar::preview::people;
use crate::button::preview::row;
use crate::form::TextField;
use crate::registry::{Component, Scope, Status};

/// What the live picker keeps.
struct Live {
    field: Entity<TextField>,
    chosen: Vec<usize>,
    current: usize,
}

/// `people` as found, those in `chosen` marked.
fn found(people: &[Person], chosen: &[usize]) -> Vec<Found> {
    people
        .iter()
        .enumerate()
        .map(|(i, person)| Found {
            person: person.clone(),
            chosen: chosen.contains(&i),
        })
        .collect()
}

impl Component for PeoplePicker {
    const NAME: &'static str = "People picker";
    const SCOPE: Scope = Scope::People;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Choosing people by name: a new message's, a group's, a \
        private channel's (docs/04 §9.11). Type to search; ↑ ↓ and Enter choose without leaving \
        the field; Backspace in the empty field drops the last chosen.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let everyone = people();
        let state = window.use_keyed_state("people-picker-preview", cx, |_, cx| Live {
            field: cx.new(|cx| TextField::filter("To", cx)),
            chosen: vec![0],
            current: 1,
        });
        let waiting = window.use_keyed_state("people-picker-waiting", cx, |_, cx| {
            TextField::filter("Add people", cx)
        });
        let refused = window.use_keyed_state("people-picker-refused", cx, |_, cx| {
            TextField::filter("Add people", cx)
        });
        let (field, chosen, current) = {
            let live = state.read(cx);
            (live.field.clone(), live.chosen.clone(), live.current)
        };
        let shown = everyone.len();
        let theme = cx.theme().clone();
        let live = people_picker("picker-live", "People", &field)
            .chosen(chosen.iter().map(|&i| everyone[i].clone()).collect())
            .found(found(&everyone, &chosen), Some(current))
            .on_act(move |act, window, cx| {
                state.update(cx, |s, _| match act {
                    PickerAct::Choose(i) => {
                        s.current = i;
                        if s.chosen.contains(&i) {
                            s.chosen.retain(|c| *c != i);
                        } else {
                            s.chosen.push(i);
                        }
                    }
                    PickerAct::Drop(i) => {
                        s.chosen.remove(i);
                    }
                    PickerAct::Move(by) => {
                        s.current = s.current.saturating_add_signed(by).min(shown - 1);
                    }
                });
                window.refresh();
            });
        let waiting = people_picker("picker-waiting", "People found", &waiting)
            .status(Some("Searching…"))
            .locked(true)
            .chosen(everyone[1..3].to_vec());
        let refused = people_picker("picker-refused", "People to add", &refused)
            .chosen(everyone[3..4].to_vec())
            .problems(vec![SharedString::new_static(
                "Kenji Sato: Only members of the workspace can be added.",
            )]);
        let wide = theme.size.dialog_sm;
        let at = |picker: PeoplePicker| div().w(wide).child(picker).into_any_element();
        div()
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row("Live: one chosen", [at(live)], &theme))
            .child(row("While adding, and searching", [at(waiting)], &theme))
            .child(row("Someone refused", [at(refused)], &theme))
            .into_any_element()
    }
}
