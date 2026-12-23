//! The "Create a channel" dialog's body (slice 5.1; the sample's `overlays.create-channel`):
//! the tabs Channel and Category over their panels.
//!
//! - **Channel:** the name with its rules ticked as it is typed (lowercase letters, digits and
//!   hyphens; 80 characters or fewer; not used by another channel), the topic, the type (text,
//!   forum or announcement, each saying what it is for), the category when the workspace has
//!   any, and Private, with the first people besides you (the shared [`PeoplePicker`]).
//! - **Category:** its name, for those who may make one; else why not.
//!
//! The dialog's Create asks [`CreateView::submit`]; a refusal shows under the field it is about.

use gpui::{Context, Entity, EventEmitter, FocusHandle, SharedString, Subscription};
use kizuna_client_core::backend::conversation::limits::BAD_PRIVATE_MEMBERS;
use kizuna_client_core::backend::{CategoryId, ChannelKind, PersonId};
use kizuna_client_view::channels::create::{
    CategoryChoice, NameCheck, category_choices, check_category, check_channel, kinds, may_create,
};
use kizuna_client_view::channels::words::{
    CATEGORY, CATEGORY_HINT, CATEGORY_NAME, CHANNEL_NAME, CREATE_TABS, FIRST_PEOPLE_HINT, KIND,
    NAME_HINT, NAME_RULES, PRIVATE, PRIVATE_HINT, PUBLIC_HINT, TAB_CATEGORY, TAB_CHANNEL, TOPIC,
    TOPIC_HINT,
};
use kizuna_client_view::people::{Picker, PickerMode};
use kizuna_session::channels::NO_CATEGORIES;
use kizuna_session::{PeoplePicker, PeoplePickerEvent, Session, WorkspaceId, rendered};
use kizuna_ui_kit::TextEditorEvent;
use kizuna_ui_kit::choice::{radio, radio_group, switch, tab, tabs};
use kizuna_ui_kit::form::{FormField, TextField, rules};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::callout;
use kizuna_ui_kit::text::muted;

use crate::names::CREATE_VIEW;

/// What Create makes, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Made {
    Channel {
        name: String,
        kind: ChannelKind,
        topic: String,
        category: Option<CategoryId>,
        private: bool,
        /// A private one's first people, besides you.
        members: Vec<PersonId>,
    },
    Category {
        name: String,
    },
}

/// Enter in a field: as the dialog's Create.
pub(crate) struct Submitted;

/// The dialog's body.
pub(crate) struct CreateView {
    session: Entity<Session>,
    workspace: WorkspaceId,
    /// 0: Channel, 1: Category.
    tab: usize,
    name: Entity<TextField>,
    topic: Entity<TextField>,
    category_name: Entity<TextField>,
    category: usize,
    /// The chosen type: an index into [`kinds`] (0: Text).
    kind: usize,
    private: bool,
    /// Its first people, once Private was on (kept while it is off again).
    people: Option<(Entity<PeoplePicker>, Subscription)>,
    /// Create was pressed: the name's problem shows.
    tried: bool,
    /// The server's refusal, under the name.
    problem: Option<SharedString>,
    /// The last refusal was about its first people.
    about_people: bool,
    select: FocusHandle,
    private_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Submitted> for CreateView {}

/// The text typed in `field`.
pub(crate) fn typed(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

impl CreateView {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        category_tab: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| TextField::single_line(CHANNEL_NAME, cx));
        let topic = cx.new(|cx| TextField::single_line(TOPIC, cx));
        let category_name = cx.new(|cx| TextField::single_line(CATEGORY_NAME, cx));
        let mut subscriptions = Vec::new();
        for field in [&name, &topic, &category_name] {
            let editor = field.read(cx).editor().clone();
            subscriptions.push(cx.subscribe(
                &editor,
                |view: &mut Self, _, event: &TextEditorEvent, cx| match event {
                    TextEditorEvent::Changed => {
                        view.problem = None;
                        view.show_error(cx);
                        cx.notify();
                    }
                    TextEditorEvent::Submit => cx.emit(Submitted),
                },
            ));
        }
        Self {
            session,
            workspace,
            tab: usize::from(category_tab),
            name,
            topic,
            category_name,
            category: 0,
            kind: 0,
            private: false,
            people: None,
            tried: false,
            problem: None,
            about_people: false,
            select: cx.focus_handle().tab_stop(true),
            private_focus: cx.focus_handle().tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    /// Where focus goes as the dialog opens: the open tab's name field.
    pub(crate) fn first_focus(&self, cx: &App) -> FocusHandle {
        let field = if self.tab == 0 {
            &self.name
        } else {
            &self.category_name
        };
        field.read(cx).editor().read(cx).focus_handle().clone()
    }

    /// Where what went wrong last shows: its first people, or the open tab's name.
    pub(crate) fn problem_focus(&self, cx: &App) -> FocusHandle {
        match &self.people {
            Some((picker, _)) if self.about_people => picker.read(cx).field_focus(cx),
            _ => self.first_focus(cx),
        }
    }

    /// Starts with `category` chosen (a category's +, its menu's Create channel).
    pub(crate) fn choose_category(&mut self, category: CategoryId, cx: &mut Context<Self>) {
        if let Some(at) = self.choices(cx).iter().position(|c| c.id == Some(category)) {
            self.category = at;
            cx.notify();
        }
    }

    /// The category choices, from the workspace's list as it is now.
    fn choices(&self, cx: &App) -> Vec<CategoryChoice> {
        category_choices(self.session.read(cx).channels().get(self.workspace))
    }

    fn check(&self, cx: &App) -> NameCheck {
        check_channel(
            &typed(&self.name, cx),
            self.session.read(cx).channels().get(self.workspace),
        )
    }

    /// What is wrong, under the open tab's name (its editor holds a text field's error).
    fn show_error(&self, cx: &mut Context<Self>) {
        let (name, error) = if self.tab == 1 {
            (&self.category_name, self.problem.clone())
        } else {
            let typed_any = !typed(&self.name, cx).trim().is_empty();
            let checked = || (self.tried || typed_any).then(|| self.check(cx).error)?;
            let error = self.problem.clone();
            (&self.name, error.or_else(|| checked().map(Into::into)))
        };
        let editor = name.read(cx).editor().clone();
        editor.update(cx, |e, cx| e.set_error(error, cx));
    }

    /// Create: what to make, or `None` with the problem shown.
    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) -> Option<Made> {
        let made = self.checked(cx);
        self.show_error(cx);
        made
    }

    fn checked(&mut self, cx: &mut Context<Self>) -> Option<Made> {
        self.tried = true;
        self.problem = None;
        self.about_people = false;
        cx.notify();
        let list = self.session.read(cx).channels().get(self.workspace);
        if self.tab == 1 {
            if !may_create(list)[1].0 {
                return None;
            }
            return match check_category(&typed(&self.category_name, cx), list) {
                Ok(name) => Some(Made::Category { name }),
                Err(why) => {
                    self.problem = Some(why.into());
                    None
                }
            };
        }
        let name = self.check(cx).name?;
        let category = self.choices(cx).get(self.category).and_then(|c| c.id);
        let kind = kinds()
            .get(self.kind)
            .filter(|k| k.soon.is_none())
            .map_or(ChannelKind::Text, |k| k.kind);
        Some(Made::Channel {
            name,
            kind,
            topic: typed(&self.topic, cx).trim().to_owned(),
            category,
            private: self.private,
            members: self
                .people
                .as_ref()
                .filter(|_| self.private)
                .map(|(picker, _)| picker.read(cx).picker().chosen_ids())
                .unwrap_or_default(),
        })
    }

    /// Private turned on or off; on, its first people can be chosen.
    fn set_private(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.private = on;
        if on && self.people.is_none() {
            let (session, workspace) = (self.session.clone(), self.workspace);
            let me = session.read(cx).engine().me();
            let picker = Picker::new(PickerMode::FirstIn { workspace }, me);
            let view = cx.new(|cx| PeoplePicker::new(session, picker, window, cx));
            let entered = cx.subscribe(&view, |_, _, event: &PeoplePickerEvent, cx| {
                if *event == PeoplePickerEvent::Submit {
                    cx.emit(Submitted);
                }
            });
            self.people = Some((view, entered));
        }
        cx.notify();
    }

    /// The server's refusal, under the open tab's name, or under its first people if it is about
    /// them.
    pub(crate) fn set_problem(&mut self, why: SharedString, cx: &mut Context<Self>) {
        if self.private
            && why == BAD_PRIVATE_MEMBERS
            && let Some((picker, _)) = &self.people
        {
            picker.update(cx, |p, cx| p.set_problem(Some(why), cx));
            self.about_people = true;
            return;
        }
        self.problem = Some(why);
        self.show_error(cx);
        cx.notify();
    }

    fn channel_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let check = self.check(cx);
        let rule_list = check
            .rules
            .iter()
            .fold(rules("create-name-rules", NAME_RULES), |r, (text, met)| {
                r.rule(*text, *met)
            });
        let kind_choices = kinds();
        let soon = kind_choices.iter().find_map(|k| k.soon);
        let this = cx.weak_entity();
        let kind = kind_choices
            .iter()
            .fold(radio_group("create-kind", KIND), |group, k| {
                group.child(radio(k.label).disabled(k.soon.is_some()))
            })
            .horizontal(true)
            .chosen(Some(self.kind))
            .on_change(move |i, _, cx| {
                this.update(cx, |v, cx| {
                    v.kind = i;
                    cx.notify();
                })
                .ok();
            });
        let choices = self.choices(cx);
        let this = cx.weak_entity();
        let category = (choices.len() > 1).then(|| {
            let options = choices.iter().map(|c| option(c.label.clone()));
            FormField::choice(
                "create-category-field",
                select("create-category", CATEGORY, options)
                    .value(Some(self.category))
                    .focusable(&self.select)
                    .on_change(move |i, _, cx| {
                        this.update(cx, |v, cx| {
                            v.category = i;
                            cx.notify();
                        })
                        .ok();
                    }),
            )
        });
        let this = cx.weak_entity();
        let private = switch("create-private", PRIVATE)
            .toggle_state(self.private)
            .focusable(&self.private_focus)
            .on_toggle(move |on, window, cx| {
                this.update(cx, |v, cx| v.set_private(on, window, cx)).ok();
            });
        let s = cx.theme().space;
        div()
            .flex()
            .flex_col()
            .gap(s.s4)
            .child(FormField::text("create-name", &self.name).hint(NAME_HINT))
            .child(rule_list)
            .child(FormField::text("create-topic", &self.topic).hint(TOPIC_HINT))
            .child({
                let field = FormField::choice("create-kind-field", kind);
                field.hint(soon.unwrap_or(kind_choices[self.kind].about(self.private)))
            })
            .children(category)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.s1)
                    .child(private)
                    .child(muted(if self.private {
                        PRIVATE_HINT
                    } else {
                        PUBLIC_HINT
                    })),
            )
            .children(
                self.people
                    .as_ref()
                    .filter(|_| self.private)
                    .map(|(picker, _)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.s1)
                            .child(PeoplePicker::body(picker))
                            .child(muted(FIRST_PEOPLE_HINT).readable("create-people-hint"))
                    }),
            )
            .into_any_element()
    }

    fn category_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = self.session.read(cx).channels().get(self.workspace);
        let [_, (may, why)] = may_create(list);
        if !may {
            let why = why.unwrap_or(NO_CATEGORIES);
            return callout("create-category-not-allowed", Tone::Info, why).into_any_element();
        }
        FormField::text("create-category-name", &self.category_name)
            .hint(CATEGORY_HINT)
            .into_any_element()
    }
}

impl Render for CreateView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(CREATE_VIEW, cx);
        let this = cx.weak_entity();
        let tab_list = tabs("create-tabs", CREATE_TABS)
            .child(tab(TAB_CHANNEL))
            .child(tab(TAB_CATEGORY))
            .selected(self.tab)
            // Focus stays on the tab list (one Tab stop); the panel follows.
            .on_change(move |i, _, cx| {
                this.update(cx, |v, cx| {
                    v.tab = i;
                    v.problem = None;
                    v.tried = false;
                    v.show_error(cx);
                    cx.notify();
                })
                .ok();
            });
        let (label, panel) = if self.tab == 0 {
            (TAB_CHANNEL, self.channel_panel(cx))
        } else {
            (TAB_CATEGORY, self.category_panel(cx))
        };
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .child(tab_list)
            .child(
                div()
                    .id("create-panel")
                    .role(Role::TabPanel)
                    .aria_label(SharedString::new_static(label))
                    .child(panel),
            )
    }
}
