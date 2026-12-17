//! The new message picker's body (docs/04 §9.11 "new DM or group DM picker": a dialog,
//! removable chips, a list box): the To field, the people chosen as chips, a status line, and
//! the people found as the list box's options. The state is the view model's [`Picker`]; this
//! view types, searches and draws.
//!
//! **Keys.** Focus stays in the field. ↑ ↓ move the keyboard's place among the people found
//! (the list's current option, which screen readers follow); Enter chooses (or drops) the
//! person there and clears the field, or, with the field empty and someone chosen, goes (the
//! dialog's primary action); Backspace in the empty field drops the last chosen. Each chip is
//! a Tab stop that drops its person; pressing an option chooses it.

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, Styled as _, Subscription, Window,
    div,
};
use kizuna_client_core::backend::people::PEOPLE_MAX;
use kizuna_client_engine::IdentityIntent;
use kizuna_client_view::dms::{FIND_PEOPLE, PEOPLE, Picked, Picker, TO};
use kizuna_session::{
    CommandId, IdentityReply, Intent, Outcome, Reply, Session, SessionEvent, rendered,
};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::{Backspace, MoveDown, MoveUp};

use crate::names::PICKER_VIEW;

/// What the picker asks of its dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerViewEvent {
    /// Enter in the empty field with someone chosen: the dialog's primary action.
    Submit,
}

/// The picker's body. Make it with `cx.new` and [`PickerView::new`].
pub struct PickerView {
    session: Entity<Session>,
    picker: Picker,
    field: Entity<TextField>,
    /// The chips' Tab stops, one per person chosen (made as needed).
    chips: Vec<FocusHandle>,
    /// The search on its way: its id and its query.
    asked: Option<(CommandId, String)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PickerViewEvent> for PickerView {}

impl PickerView {
    pub fn new(
        session: Entity<Session>,
        picker: Picker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::filter(TO, cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_placeholder(FIND_PEOPLE, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &editor,
                window,
                |view: &mut Self, _, event: &TextEditorEvent, window, cx| match event {
                    TextEditorEvent::Changed => view.typed(cx),
                    TextEditorEvent::Submit => view.entered(window, cx),
                },
            ),
            cx.subscribe(&session, |view: &mut Self, _, event: &SessionEvent, cx| {
                view.replied(event, cx);
            }),
        ];
        Self {
            session,
            picker,
            field,
            chips: Vec::new(),
            asked: None,
            _subscriptions: subscriptions,
        }
    }

    /// The picker's state now.
    #[must_use]
    pub const fn picker(&self) -> &Picker {
        &self.picker
    }

    /// The field (tests).
    #[must_use]
    pub const fn field(&self) -> &Entity<TextField> {
        &self.field
    }

    /// Where focus starts: the field.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).editor().read(cx).focus_handle().clone()
    }

    /// Says what is wrong under the field (`None` clears it).
    pub fn set_problem(&mut self, problem: Option<SharedString>, cx: &mut Context<Self>) {
        let editor = self.field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(problem, cx));
        cx.notify();
    }

    /// No search waits any more: the field's icon stops.
    fn waited(&self, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| f.search_answered(cx));
    }

    /// The field's text now.
    fn text(&self, cx: &App) -> String {
        self.field.read(cx).editor().read(cx).editor().plain_text()
    }

    /// The field changed: search for what it says, if it is a query.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if let Some(query) = self.picker.set_query(&text) {
            let search = IdentityIntent::SearchPeople {
                query: query.clone(),
                workspace: None,
                limit: PEOPLE_MAX,
            };
            let answer = self
                .session
                .update(cx, |s, cx| s.handle(Intent::Identity(search), cx));
            match answer {
                Outcome::Sent(id) => {
                    self.asked = Some((id, query));
                    crate::list_screen::searching(&self.field, &self.session, cx);
                }
                Outcome::Refused(refusal) => {
                    self.asked = None;
                    self.picker.search_failed(&query, refusal.message());
                    self.waited(cx);
                }
                _ => {
                    self.asked = None;
                    self.waited(cx);
                }
            }
        } else if !self.picker.is_searching() {
            // Not a query (too short, or empty): no search waits.
            self.asked = None;
            self.waited(cx);
        }
        self.set_problem(None, cx);
    }

    /// Enter: chooses the person at the keyboard's place, or goes.
    fn entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.query().is_empty() {
            if self.picker.ready() {
                cx.emit(PickerViewEvent::Submit);
            }
            return;
        }
        if self.picker.current().is_some() {
            self.choose(self.picker.current(), window, cx);
        }
    }

    /// Chooses (or drops) the person found at `index`; chosen, the field clears for the next.
    fn choose(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = index else {
            return;
        };
        match self.picker.toggle(index) {
            Ok(true) => {
                let editor = self.field.read(cx).editor().clone();
                editor.update(cx, |e, cx| e.clear(window, cx));
                window.focus(&self.field_focus(cx), cx);
                self.set_problem(None, cx);
            }
            Ok(false) => {}
            Err(why) => self.set_problem(Some(why.into()), cx),
        }
    }

    /// The server answered the search on its way.
    fn replied(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let SessionEvent::Reply(id, result) = event else {
            return;
        };
        let Some((_, query)) = self.asked.take_if(|(asked, _)| *asked == *id) else {
            return;
        };
        self.waited(cx);
        let shown = match result {
            Ok(Reply::Identity(IdentityReply::People(found))) => {
                let people = self.session.read(cx).engine().people();
                let found = found
                    .iter()
                    .map(|p| Picked {
                        id: p.profile.id,
                        name: people.name(p.profile.id),
                    })
                    .collect();
                self.picker.searched(&query, found)
            }
            Ok(_) => false,
            Err(error) => self.picker.search_failed(&query, error.message()),
        };
        if shown {
            cx.notify();
        }
    }

    /// ↑ ↓ in the field.
    fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.picker.move_by(delta) {
            cx.notify();
        }
    }

    /// Backspace in the empty field drops the last chosen. The editor binds Backspace, so
    /// this catches its action on the way down; otherwise the action goes on to the editor.
    fn backspace(&mut self, cx: &mut Context<Self>) {
        if self.text(cx).is_empty() && self.picker.remove_last() {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// The chips: each drops its person.
    fn chips(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.picker.chosen().to_vec();
        while self.chips.len() < chosen.len() {
            self.chips.push(cx.focus_handle().tab_stop(true));
        }
        chosen
            .into_iter()
            .zip(&self.chips)
            .enumerate()
            .map(|(i, (person, focus))| {
                let face = Person::new(&person.id.to_string(), person.name.clone());
                let id = person.id;
                removable_chip(("dm-chosen", i), person.name)
                    .face(&face)
                    .focusable(focus)
                    .on_click(cx.listener(move |view: &mut Self, _, window, cx| {
                        view.picker.remove(id);
                        window.focus(&view.field_focus(cx), cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// The people found, as the list box's options.
    fn options(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let current = self.picker.current();
        self.picker
            .found()
            .iter()
            .enumerate()
            .map(|(i, person)| {
                let face = Person::new(&person.id.to_string(), person.name.clone());
                list_item(("dm-person", i), person.name.clone())
                    .kind(RowKind::Menu)
                    .role(RowRole::Option)
                    .leading(
                        avatar(("dm-person-face", i), &face)
                            .avatar_size(AvatarSize::S20)
                            .on(Ground::Overlay)
                            .in_row()
                            .decorative(),
                    )
                    .selected(self.picker.is_chosen(person.id))
                    .current(current == Some(i))
                    .on_click(cx.listener(move |view: &mut Self, _, window, cx| {
                        view.picker.set_current(i);
                        view.choose(Some(i), window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for PickerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PICKER_VIEW, cx);
        let s = cx.theme().space;
        let chips = self.chips(cx);
        let options = self.options(cx);
        let status = self.picker.status().map(|status| {
            let status = SharedString::from(status);
            live(
                div()
                    .id("dm-picker-status")
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .child(muted(status)),
                Politeness::Polite,
            )
        });
        div()
            .id("dm-picker")
            .flex()
            .flex_col()
            .gap(s.s3)
            .on_action(cx.listener(|view: &mut Self, _: &MoveDown, _, cx| view.move_by(1, cx)))
            .on_action(cx.listener(|view: &mut Self, _: &MoveUp, _, cx| view.move_by(-1, cx)))
            .capture_action(cx.listener(|view: &mut Self, _: &Backspace, _, cx| view.backspace(cx)))
            .child(FormField::text("dm-to", &self.field))
            .when(!chips.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(s.s2).children(chips))
            })
            .children(status)
            .child(
                div()
                    .id("dm-people")
                    .role(Role::ListBox)
                    .aria_label(SharedString::new_static(PEOPLE))
                    .flex()
                    .flex_col()
                    .children(options),
            )
    }
}
