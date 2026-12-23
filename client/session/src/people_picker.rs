//! Choosing people by name (docs/04 §9.11; owner D8): the kit's people picker over the shared
//! state ([`Picker`]), searching through the session. A new message, a group's people, a
//! private channel's people and a new private channel's first ones are chosen with it; its
//! dialog keeps the primary action and says what went wrong here.
//!
//! - **Searches wait for the typing to pause** (`delay-search`; the kit's [`Debounce`]): a name
//!   typed is one request. An emptied field clears at once. The people found before stay until
//!   the new ones come, and only the latest search's answer shows.
//! - **Enter** searches at once when the words haven't been searched yet, else chooses (or
//!   drops) the person at the keyboard's place and clears the field; in the empty field, with
//!   someone chosen, it asks the dialog to go ([`PeoplePickerEvent::Submit`]).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div,
};
use kizuna_client_core::backend::{CommandId, DirectoryReply, IdentityReply, PersonId, Reply};
use kizuna_client_engine::Outcome;
use kizuna_client_view::people::picker::{FIND_PEOPLE, PEOPLE, SEARCHING, more_refused};
use kizuna_client_view::people::{Picked, Picker};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::form::{Debounce, TextField};
use kizuna_ui_kit::people_picker::{Found, PickerAct, people_picker};
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::muted;

use crate::{Session, SessionEvent, rendered};

/// The picker's name in the render counts ([`rendered`]).
pub const PEOPLE_PICKER_VIEW: &str = "people-picker";

/// How many of the people refused say why in the notice.
const PROBLEMS_SHOWN: usize = 2;

/// What the picker says to its dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeoplePickerEvent {
    /// Enter in the empty field with someone chosen: the dialog's primary action.
    Submit,
    /// Who is chosen changed.
    Chosen,
}

/// The picker's body. Make it with `cx.new` and [`PeoplePicker::new`].
pub struct PeoplePicker {
    session: Entity<Session>,
    picker: Picker,
    field: Entity<TextField>,
    pause: Debounce,
    /// The search on its way: its id and its query.
    asked: Option<(CommandId, String)>,
    /// What was chosen is being added: nothing changes meanwhile.
    locked: bool,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<PeoplePickerEvent> for PeoplePicker {}

impl PeoplePicker {
    pub fn new(
        session: Entity<Session>,
        picker: Picker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::filter(picker.label(), cx));
        let editor = field.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_placeholder(FIND_PEOPLE, cx));
        let subscriptions = [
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
            pause: Debounce::default(),
            asked: None,
            locked: false,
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

    /// Adding starts (`true`): nothing changes until it is over, and what was refused before
    /// is asked again.
    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.locked = locked;
        if locked {
            self.picker.try_again();
        }
        cx.notify();
    }

    /// `person` was added: in it now, and no longer chosen.
    pub fn added(&mut self, person: PersonId, cx: &mut Context<Self>) {
        self.picker.added(person);
        cx.notify();
    }

    /// `person` couldn't be added, and why: they stay chosen, and [`PeoplePicker::notice`] says
    /// it.
    pub fn refused(&mut self, person: PersonId, why: &str, cx: &mut Context<Self>) {
        self.picker.refused(person, why);
        cx.notify();
    }

    /// The field's text now.
    fn text(&self, cx: &App) -> String {
        self.field.read(cx).editor().read(cx).editor().plain_text()
    }

    /// The field changed: a search once the typing pauses; emptied, the people found go now.
    fn typed(&mut self, cx: &mut Context<Self>) {
        if self.text(cx).trim().is_empty() {
            self.search(cx);
        } else {
            self.pause.restart(cx, Self::search);
        }
    }

    /// Searches for what the field says, if it is a query not searched yet.
    fn search(&mut self, cx: &mut Context<Self>) {
        self.pause.cancel();
        let text = self.text(cx);
        let Some(query) = self.picker.set_query(&text) else {
            if !self.picker.is_searching() {
                // Not a query (too short, or empty): no search waits.
                self.asked = None;
                self.field.update(cx, |f, cx| f.search_answered(cx));
            }
            self.set_problem(None, cx);
            return;
        };
        let intent = self.picker.search(query.clone());
        match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Sent(id) => {
                self.asked = Some((id, query));
                let session = self.session.downgrade();
                self.field.update(cx, |f, cx| {
                    f.search_sent(
                        move |cx| {
                            let _ = session.update(cx, |s, cx| s.announce(SEARCHING, false, cx));
                        },
                        cx,
                    );
                });
            }
            Outcome::Refused(refusal) => {
                self.asked = None;
                self.picker.search_failed(&query, refusal.message());
                self.field.update(cx, |f, cx| f.search_answered(cx));
            }
            _ => self.asked = None,
        }
        self.set_problem(None, cx);
    }

    /// Enter: searches what isn't searched yet, chooses the person at the keyboard's place, or
    /// goes.
    fn entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if text.trim().is_empty() {
            if self.picker.ready() && !self.locked {
                cx.emit(PeoplePickerEvent::Submit);
            }
        } else if text.trim() != self.picker.query() {
            self.search(cx);
        } else if let Some(at) = self.picker.current() {
            self.choose(at, window, cx);
        }
    }

    /// Chooses (or drops) the person found at `index`; the field clears for the next.
    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked {
            return;
        }
        match self.picker.toggle(index) {
            Ok(true) => {
                let editor = self.field.read(cx).editor().clone();
                editor.update(cx, |e, cx| e.clear(window, cx));
                window.focus(&self.field_focus(cx), cx);
                self.set_problem(None, cx);
                cx.emit(PeoplePickerEvent::Chosen);
            }
            Ok(false) => {}
            Err(why) => self.set_problem(Some(why.into()), cx),
        }
    }

    /// Drops the person chosen at `index`.
    fn drop_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(person) = self.picker.chosen().get(index).map(|p| p.id) else {
            return;
        };
        if !self.locked && self.picker.remove(person) {
            self.set_problem(None, cx);
            cx.emit(PeoplePickerEvent::Chosen);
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
        self.field.update(cx, |f, cx| f.search_answered(cx));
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
            Ok(Reply::Directory(DirectoryReply::Members(page))) => {
                self.picker.members_found(&query, &page.members, page.total)
            }
            Ok(_) => false,
            Err(error) => self.picker.search_failed(&query, error.message()),
        };
        if shown {
            cx.notify();
        }
    }

    /// What the person asked of the picker.
    fn act(&mut self, act: PickerAct, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            PickerAct::Choose(index) => self.choose(index, window, cx),
            PickerAct::Drop(index) => self.drop_at(index, cx),
            PickerAct::Move(by) => {
                if self.picker.move_by(by) {
                    cx.notify();
                }
            }
        }
    }

    /// `picked` as the kit draws people.
    fn face(picked: &Picked) -> Person {
        Person::new(&picked.id.to_string(), picked.name.clone())
    }

    /// Why those refused couldn't be added, for the dialog's notice (over its buttons, in sight
    /// however far the picker scrolled): the first two, and how many more.
    #[must_use]
    pub fn notice(&self, cx: &App) -> Option<AnyElement> {
        let problems = self.picker.problems();
        let more = problems.len().saturating_sub(PROBLEMS_SHOWN);
        (!problems.is_empty()).then(|| {
            div()
                .debug_selector(|| "people-refused".into())
                .flex()
                .flex_col()
                .gap(cx.theme().space.s2)
                .children(
                    problems
                        .into_iter()
                        .take(PROBLEMS_SHOWN)
                        .enumerate()
                        .map(|(i, why)| inline_error(("people-problem", i), why)),
                )
                .when(more > 0, |lines| {
                    lines.child(muted(more_refused(more)).readable("people-problems-more"))
                })
                .into_any_element()
        })
    }

    /// The picker as an element, for a dialog's body.
    #[must_use]
    pub fn body(view: &Entity<Self>) -> AnyElement {
        view.clone().into_any_element()
    }
}

impl Render for PeoplePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PEOPLE_PICKER_VIEW, cx);
        let me = cx.weak_entity();
        let p = &self.picker;
        let found = p
            .found()
            .iter()
            .map(|person| Found {
                person: Self::face(person),
                chosen: p.is_chosen(person.id),
            })
            .collect();
        people_picker("people-picker", PEOPLE, &self.field)
            .chosen(p.chosen().iter().map(Self::face).collect())
            .found(found, p.current())
            .status(p.status())
            .locked(self.locked)
            .on_act(move |act, window, cx| {
                let _ = me.update(cx, |view, cx| view.act(act, window, cx));
            })
    }
}
